#pragma once

// X-Ray's object scheduler (OpenXRay xrEngine CSheduler, xrSheduler.cpp; ISheduled.h), the part
// for objects that aren't updated every frame. Plain C++.
//
// An object on the level isn't updated every frame: the scheduler calls its shedule_Update (its
// script binder's update, a person's or monster's thinking) every so many milliseconds, between
// its own shortest and longest interval, the longer the further it is from the camera
// (shedule_Scale), and stops for the frame once it has used its time, which grows while it
// falls behind and shrinks while it keeps up.
//
// Objects are known by an id, not a pointer: what they are and whether they still exist is asked
// through the functions given to Update, so an object may go while another's update runs.

#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <vector>

namespace noolith
{
class ObjectScheduler
{
public:
    // What the scheduler asks an object for (SchedulerData and ISheduled::shedule_Scale).
    struct Scheduled
    {
        std::uint32_t tMin = 20;   // shedule.t_min: the shortest time between updates, ms (ScheduledBase's)
        std::uint32_t tMax = 1000; // shedule.t_max: the longest
        float scale = 0.0f;        // shedule_Scale: 0 the shortest interval .. 1 the longest (CGameObject: camera distance / 200 m)
    };
    // False if the object is gone or needs no more updates (shedule_Needed): it leaves the scheduler.
    using QueryFn = std::function<bool(std::uint32_t id, Scheduled& scheduled)>;
    // shedule_Update: dt is the time since the object's last update, ms.
    using UpdateFn = std::function<void(std::uint32_t id, std::uint32_t dt)>;

    // CSheduler::Register: the object's first update comes on the next step after timeGlobal.
    NOOLITH_DATA_API void Register(std::uint32_t id, std::uint32_t timeGlobal);
    // CSheduler::Unregister, also from inside an update (the object's own or another's).
    NOOLITH_DATA_API void Unregister(std::uint32_t id);
    NOOLITH_DATA_API bool Registered(std::uint32_t id) const;
    NOOLITH_DATA_API void Clear();

    // CSheduler::Update (ProcessStep): the updates due at timeGlobal (Device.dwTimeGlobal, ms),
    // the longest overdue first, until the frame's time is used. Returns how many were made.
    NOOLITH_DATA_API std::uint32_t Update(std::uint32_t timeGlobal, const QueryFn& query, const UpdateFn& update);

    // The time between two updates of an object, ms (ProcessStep's dwUpdate).
    NOOLITH_DATA_API static std::uint32_t Interval(const Scheduled& scheduled);

    std::size_t Count() const { return items.size(); }
    // psShedulerCurrent: the milliseconds a step may take, 3..66 (10 to start with).
    float Load() const { return current; }

    // The clock the frame's time is measured with, in ms (tests set their own).
    std::function<double()> clock;

private:
    // CSheduler::Item
    struct Item
    {
        std::uint32_t timeForExecute = 0;
        std::uint32_t timeOfLastExecute = 0;
        std::uint32_t id = 0;
        bool gone = false; // unregistered (X-Ray's Object = nullptr): dropped when it comes up
        bool operator<(const Item& other) const { return timeForExecute > other.timeForExecute; }
    };
    void Push(const Item& item);
    void Pop();

    std::vector<Item> items; // a heap, the earliest first
    std::vector<Item> processed;
    bool processing = false;
    std::uint32_t currentId = 0;
    bool currentGone = false;
    float current = 10.0f; // psShedulerCurrent
    float target = 10.0f;  // psShedulerTarget
};
} // namespace noolith
