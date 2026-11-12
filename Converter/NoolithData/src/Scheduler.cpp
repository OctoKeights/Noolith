#include "NoolithData/Scheduler.h"

#include <algorithm>
#include <chrono>
#include <cmath>

namespace noolith
{
namespace
{
const float kReaction = 0.1f; // psShedulerReaction

double SteadyMs()
{
    return std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now().time_since_epoch()).count();
}
} // namespace

void ObjectScheduler::Push(const Item& item)
{
    items.push_back(item);
    std::push_heap(items.begin(), items.end());
}

void ObjectScheduler::Pop()
{
    std::pop_heap(items.begin(), items.end());
    items.pop_back();
}

void ObjectScheduler::Register(std::uint32_t id, std::uint32_t timeGlobal)
{
    // CSheduler::internal_Register: due from now on, so on the next step (a step takes what was
    // due before its own time).
    Item item;
    item.timeForExecute = timeGlobal;
    item.timeOfLastExecute = timeGlobal;
    item.id = id;
    Push(item);
}

void ObjectScheduler::Unregister(std::uint32_t id)
{
    // CSheduler::internal_Unregister: the item stays in the heap without its object, and goes
    // when it comes up; the object being updated just isn't put back.
    for (Item& item : items)
        if (item.id == id)
            item.gone = true;
    for (Item& item : processed)
        if (item.id == id)
            item.gone = true;
    if (processing && currentId == id)
        currentGone = true;
}

bool ObjectScheduler::Registered(std::uint32_t id) const
{
    auto has = [id](const std::vector<Item>& list) {
        return std::any_of(list.begin(), list.end(), [id](const Item& item) { return item.id == id && !item.gone; });
    };
    return has(items) || has(processed) || (processing && currentId == id && !currentGone);
}

void ObjectScheduler::Clear()
{
    items.clear();
    processed.clear();
    currentGone = true;
}

std::uint32_t ObjectScheduler::Interval(const Scheduled& scheduled)
{
    // ProcessStep: from max(30, t_min) to (1000 + t_max) / 2 by the object's scale.
    const std::uint32_t low = std::max<std::uint32_t>(30, scheduled.tMin);
    const std::uint32_t high = (1000 + scheduled.tMax) / 2;
    const double span = (static_cast<double>(high) - static_cast<double>(low)) * static_cast<double>(scheduled.scale);
    double interval = static_cast<double>(low) + std::floor(span);
    // clamp(dwUpdate, max(dwMin, 20), dwMax), as X-Ray's clamp does it (the lower bound first).
    if (!(interval >= static_cast<double>(low)))
        interval = low;
    else if (interval > static_cast<double>(high))
        interval = high;
    return static_cast<std::uint32_t>(interval);
}

std::uint32_t ObjectScheduler::Update(std::uint32_t timeGlobal, const QueryFn& query, const UpdateFn& update)
{
    // CSheduler::Update: this step may take psShedulerCurrent milliseconds.
    const auto now = [this] { return clock ? clock() : SteadyMs(); };
    const double limit = now() + std::ceil(current);

    // CSheduler::ProcessStep
    processing = true;
    std::uint32_t updated = 0;
    for (int i = 0; !items.empty() && items.front().timeForExecute < timeGlobal; ++i)
    {
        Item item = items.front();
        Scheduled scheduled;
        if (item.gone || !query(item.id, scheduled))
        {
            Pop();
            continue;
        }
        Pop();

        const std::uint32_t elapsed = timeGlobal - item.timeOfLastExecute;
        const std::uint32_t interval = Interval(scheduled);

        currentId = item.id;
        currentGone = false;
        update(item.id, std::clamp<std::uint32_t>(elapsed, 1, std::max<std::uint32_t>(scheduled.tMax, 1000)));
        ++updated;
        if (currentGone)
            continue; // unregistered by its own update

        item.timeForExecute = timeGlobal + interval;
        item.timeOfLastExecute = timeGlobal;
        processed.push_back(item);

        // Every third update: out of time for this frame? Then the next steps get more.
        if (i % 3 != 3 - 1)
            continue;
        if (now() > limit)
        {
            target += kReaction * 3;
            break;
        }
    }
    currentGone = false;
    processing = false;
    while (!processed.empty())
    {
        if (!processed.back().gone)
            Push(processed.back());
        processed.pop_back();
    }
    target -= kReaction;

    target = std::clamp(target, 3.0f, 66.0f);
    current = 0.9f * current + 0.1f * target;
    return updated;
}
} // namespace noolith
