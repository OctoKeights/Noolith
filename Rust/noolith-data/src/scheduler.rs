//! X-Ray's object scheduler, for objects that aren't updated every frame. The
//! port of `Converter/NoolithData/src/Scheduler.cpp` (OpenXRay xrEngine's
//! `CSheduler`, xrSheduler.cpp and ISheduled.h).
//!
//! An object on the level isn't updated every frame. The scheduler calls its
//! `shedule_Update` (its script binder's update, a person's or monster's
//! thinking) every so many milliseconds, between its own shortest and longest
//! interval, the longer the further it is from the camera (`shedule_Scale`). It
//! stops for the frame once it has used its time, which grows while it falls
//! behind and shrinks while it keeps up.
//!
//! Objects are known by an id, not a reference. What they are and whether they
//! still exist is asked through the query function, so an object may go while
//! another's update runs.
//!
//! An update may do anything, unregistering objects included, so the scheduler
//! does not hold on to itself while one runs. A step is `begin_step`, then
//! `next_due` for each object to update (the caller runs the update between two
//! calls), then `end_step`. `update` does the three for a caller whose updates
//! need nothing but the scheduler.

/// What the scheduler asks an object for (`SchedulerData` and
/// `ISheduled::shedule_Scale`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheduled {
    /// `shedule.t_min`: the shortest time between updates in ms
    /// (`ScheduledBase`'s).
    pub t_min: u32,
    /// `shedule.t_max`: the longest.
    pub t_max: u32,
    /// `shedule_Scale`: from 0 for the shortest interval to 1 for the longest
    /// (`CGameObject`: camera distance / 200 m).
    pub scale: f32,
}

impl Default for Scheduled {
    fn default() -> Scheduled {
        Scheduled {
            t_min: 20,
            t_max: 1000,
            scale: 0.0,
        }
    }
}

/// `CSheduler::Item`.
#[derive(Clone, Copy, Debug, Default)]
struct Item {
    time_for_execute: u32,
    time_of_last_execute: u32,
    id: u32,
    /// Unregistered (X-Ray's `Object = nullptr`): dropped when it comes up.
    gone: bool,
}

/// The heap's order: the earliest first.
fn less(a: &Item, b: &Item) -> bool {
    a.time_for_execute > b.time_for_execute
}

/// `psShedulerReaction`.
const REACTION: f32 = 0.1;

fn steady_ms() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

pub struct ObjectScheduler {
    /// A heap, the earliest first.
    items: Vec<Item>,
    processed: Vec<Item>,
    processing: bool,
    current_id: u32,
    current_gone: bool,
    /// `psShedulerCurrent`.
    current: f32,
    /// `psShedulerTarget`.
    target: f32,
    /// The clock the frame's time is measured with, in ms. Tests set their own.
    pub clock: Option<Box<dyn Fn() -> f64>>,

    // The step in progress (`ProcessStep`'s locals).
    step_time: u32,
    step_limit: f64,
    step_index: u32,
    step_updated: u32,
    step_stopped: bool,
    /// The object whose update the caller is running, and the interval to its next
    /// one.
    pending: Option<(Item, u32)>,
}

impl Default for ObjectScheduler {
    fn default() -> ObjectScheduler {
        ObjectScheduler::new()
    }
}

impl ObjectScheduler {
    pub fn new() -> ObjectScheduler {
        ObjectScheduler {
            items: Vec::new(),
            processed: Vec::new(),
            processing: false,
            current_id: 0,
            current_gone: false,
            current: 10.0,
            target: 10.0,
            clock: None,
            step_time: 0,
            step_limit: 0.0,
            step_index: 0,
            step_updated: 0,
            step_stopped: false,
            pending: None,
        }
    }

    /// `std::push_heap`. It is the same in the C++ standard libraries the game was
    /// built with, so objects due at the same time come up in the same order.
    fn push(&mut self, item: Item) {
        self.items.push(item);
        self.sift_up(self.items.len() - 1, 0, item);
    }

    fn sift_up(&mut self, mut hole: usize, top: usize, value: Item) {
        while hole > top {
            let parent = (hole - 1) / 2;
            if !less(&self.items[parent], &value) {
                break;
            }
            self.items[hole] = self.items[parent];
            hole = parent;
        }
        self.items[hole] = value;
    }

    /// `std::pop_heap` and `pop_back`.
    fn pop(&mut self) {
        let Some(value) = self.items.pop() else {
            return;
        };
        let length = self.items.len();
        if length == 0 {
            return;
        }
        // The hole left at the top goes down to a leaf along the larger children, then
        // the last item goes up from there.
        let mut hole = 0usize;
        let mut child = 0usize;
        let last_parent = (length - 1) / 2;
        while child < last_parent {
            child = 2 * child + 2;
            if less(&self.items[child], &self.items[child - 1]) {
                child -= 1;
            }
            self.items[hole] = self.items[child];
            hole = child;
        }
        if child == last_parent && length.is_multiple_of(2) {
            self.items[hole] = self.items[length - 1];
            hole = length - 1;
        }
        self.sift_up(hole, 0, value);
    }

    /// `CSheduler::Register`: the object's first update comes on the next step
    /// after `time_global`.
    pub fn register(&mut self, id: u32, time_global: u32) {
        // `CSheduler::internal_Register`: due from now on, so on the next step (a step
        // takes what was due before its own time).
        self.push(Item {
            time_for_execute: time_global,
            time_of_last_execute: time_global,
            id,
            gone: false,
        });
    }

    /// `CSheduler::Unregister`, also during an update (the object's own or
    /// another's).
    pub fn unregister(&mut self, id: u32) {
        // `CSheduler::internal_Unregister`: the item stays in the heap without its
        // object, and goes when it comes up. The object being updated just isn't put
        // back.
        for item in self.items.iter_mut().chain(self.processed.iter_mut()) {
            if item.id == id {
                item.gone = true;
            }
        }
        if self.processing && self.current_id == id {
            self.current_gone = true;
        }
    }

    pub fn registered(&self, id: u32) -> bool {
        let has = |list: &[Item]| list.iter().any(|item| item.id == id && !item.gone);
        has(&self.items)
            || has(&self.processed)
            || (self.processing && self.current_id == id && !self.current_gone)
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.processed.clear();
        self.current_gone = true;
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// `psShedulerCurrent`: the milliseconds a step may take, from 3 to 66 (10 to
    /// start with).
    pub fn load(&self) -> f32 {
        self.current
    }

    /// Returns the time between two updates of an object in ms (`ProcessStep`'s
    /// `dwUpdate`).
    pub fn interval(scheduled: &Scheduled) -> u32 {
        // `ProcessStep`: from max(30, t_min) to (1000 + t_max) / 2, by the object's
        // scale.
        let low = scheduled.t_min.max(30);
        let high = 1000u32.wrapping_add(scheduled.t_max) / 2;
        let span = (f64::from(high) - f64::from(low)) * f64::from(scheduled.scale);
        let mut interval = f64::from(low) + span.floor();
        // `clamp(dwUpdate, max(dwMin, 20), dwMax)`, as X-Ray's clamp does it (the lower
        // bound first).
        if interval.is_nan() || interval < f64::from(low) {
            interval = f64::from(low);
        } else if interval > f64::from(high) {
            interval = f64::from(high);
        }
        interval as u32
    }

    fn now(&self) -> f64 {
        match &self.clock {
            Some(clock) => clock(),
            None => steady_ms(),
        }
    }

    /// `CSheduler::Update`'s start: the step for `time_global`
    /// (`Device.dwTimeGlobal`, ms) may take `psShedulerCurrent` milliseconds.
    pub fn begin_step(&mut self, time_global: u32) {
        self.step_time = time_global;
        self.step_limit = self.now() + f64::from(self.current.ceil());
        self.step_index = 0;
        self.step_updated = 0;
        self.step_stopped = false;
        self.pending = None;
        self.processing = true;
    }

    /// What `ProcessStep` does after an object's update: back into the queue unless
    /// the update unregistered it, and after every third, a look at the clock.
    fn finish_pending(&mut self) {
        let Some((mut item, interval)) = self.pending.take() else {
            return;
        };
        if !self.current_gone {
            item.time_for_execute = self.step_time.wrapping_add(interval);
            item.time_of_last_execute = self.step_time;
            self.processed.push(item);
            // Every third update: out of time for this frame? Then the next steps get more.
            if self.step_index % 3 == 2 && self.now() > self.step_limit {
                self.target += REACTION * 3.0;
                self.step_stopped = true;
            }
        }
        self.step_index += 1;
    }

    /// `CSheduler::ProcessStep`, one object at a time: returns the next object due
    /// in this step, the longest overdue first, as `(id, dt)` for its
    /// `shedule_Update`, where dt is the time since its last update in ms. Returns
    /// `None` when nothing more is due or the frame's time is used.
    ///
    /// `query` is false for an object that is gone or needs no more updates
    /// (`shedule_Needed`), and it leaves the scheduler.
    pub fn next_due(
        &mut self,
        query: &mut dyn FnMut(u32, &mut Scheduled) -> bool,
    ) -> Option<(u32, u32)> {
        self.finish_pending();
        if self.step_stopped || !self.processing {
            return None;
        }
        while let Some(&item) = self.items.first() {
            if item.time_for_execute >= self.step_time {
                break;
            }
            let mut scheduled = Scheduled::default();
            if item.gone || !query(item.id, &mut scheduled) {
                self.pop();
                self.step_index += 1;
                continue;
            }
            self.pop();
            let elapsed = self.step_time.wrapping_sub(item.time_of_last_execute);
            self.current_id = item.id;
            self.current_gone = false;
            self.pending = Some((item, ObjectScheduler::interval(&scheduled)));
            self.step_updated += 1;
            return Some((item.id, elapsed.clamp(1, scheduled.t_max.max(1000))));
        }
        None
    }

    /// Ends the step: the updated objects go back into the queue, and the time a
    /// step may take follows how this one went. Returns how many updates were made.
    pub fn end_step(&mut self) -> u32 {
        self.finish_pending();
        self.current_gone = false;
        self.processing = false;
        while let Some(item) = self.processed.pop() {
            if !item.gone {
                self.push(item);
            }
        }
        self.target -= REACTION;
        self.target = self.target.clamp(3.0, 66.0);
        self.current = 0.9 * self.current + 0.1 * self.target;
        self.step_updated
    }

    /// `CSheduler::Update` (`ProcessStep`): makes the updates due at `time_global`,
    /// the longest overdue first, until the frame's time is used. `update` is
    /// `shedule_Update`, given the scheduler (to unregister with), the object's id
    /// and the time since its last update in ms. Returns how many were made.
    pub fn update(
        &mut self,
        time_global: u32,
        query: &mut dyn FnMut(u32, &mut Scheduled) -> bool,
        update: &mut dyn FnMut(&mut ObjectScheduler, u32, u32),
    ) -> u32 {
        self.begin_step(time_global);
        while let Some((id, dt)) = self.next_due(query) {
            update(self, id, dt);
        }
        self.end_step()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    #[test]
    fn intervals() {
        // `CSheduler`'s intervals: a person or monster (`CCustomMonster`: t_min 100,
        // t_max 250).
        let mut monster = Scheduled {
            t_min: 100,
            t_max: 250,
            scale: 0.0,
        };
        assert_eq!(ObjectScheduler::interval(&monster), 100); // at the camera every 100 ms
        monster.scale = 0.5; // 100 m away
        assert_eq!(ObjectScheduler::interval(&monster), 362);
        monster.scale = 5.0; // 1 km away
        assert_eq!(ObjectScheduler::interval(&monster), 625); // (1000 + t_max) / 2

        // `CActor`: t_min = t_max = 1, so never more often than every 30 ms.
        assert_eq!(
            ObjectScheduler::interval(&Scheduled {
                t_min: 1,
                t_max: 1,
                scale: 0.0
            }),
            30
        );
        // `ScheduledBase`: 20 .. 1000, so a plain object at 200 m every second.
        assert_eq!(
            ObjectScheduler::interval(&Scheduled {
                scale: 1.0,
                ..Scheduled::default()
            }),
            1000
        );
    }

    #[test]
    fn updates_by_distance_and_unregistering() {
        // Three monsters at 0, 100 and 200 m, with a frame every 16 ms for 2 s.
        let mut scheduler = ObjectScheduler::new();
        scheduler.clock = Some(Box::new(|| 0.0));
        let mut deltas: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let scales = [0.0f32, 0.5, 1.0];
        let mut query = |id: u32, s: &mut Scheduled| {
            *s = Scheduled {
                t_min: 100,
                t_max: 250,
                scale: scales[id as usize],
            };
            true
        };
        for id in 0..3 {
            scheduler.register(id, 1000);
        }
        let mut record =
            |_: &mut ObjectScheduler, id: u32, dt: u32| deltas.entry(id).or_default().push(dt);
        // Nothing on the step it registered in.
        assert_eq!(scheduler.update(1000, &mut query, &mut record), 0);
        for time in (1016..=3000).step_by(16) {
            scheduler.update(time, &mut query, &mut record);
        }
        // The nearer, the more often.
        assert_eq!(
            (deltas[&0].len(), deltas[&1].len(), deltas[&2].len()),
            (18, 6, 4)
        );
        // dt is the time since the object's last update.
        assert_eq!(
            (deltas[&0][0], deltas[&0][1], deltas[&1][1], deltas[&2][1]),
            (16, 112, 368, 640)
        );
        assert!(scheduler.registered(1) && scheduler.count() == 3);

        // An object that unregisters another, and one that unregisters itself, in their
        // updates.
        let mut calls = [0u32; 3];
        let mut leaving = |scheduler: &mut ObjectScheduler, id: u32, _: u32| {
            calls[id as usize] += 1;
            if id == 0 {
                scheduler.unregister(0);
            }
            scheduler.unregister(2);
        };
        for time in (4000..=6000).step_by(16) {
            scheduler.update(time, &mut query, &mut leaving);
        }
        assert!(calls[0] == 1 && calls[2] == 0 && calls[1] > 3);
        assert!(!scheduler.registered(0) && !scheduler.registered(2) && scheduler.count() == 1);
        // `shedule_Needed` false: gone for good.
        scheduler.update(7000, &mut |_, _| false, &mut |_, _, _| ());
        assert_eq!(scheduler.count(), 0);
    }

    #[test]
    fn the_frames_time() {
        // 30 objects all due, each update taking 4 ms. A step stops after the third
        // update past its time (10 ms to start with), the rest wait for the next
        // frames, and the time allowed grows while it falls behind.
        let fake_clock = Rc::new(Cell::new(0.0f64));
        let mut busy = ObjectScheduler::new();
        let clock = fake_clock.clone();
        busy.clock = Some(Box::new(move || clock.get()));
        for id in 0..30 {
            busy.register(id, 0);
        }
        let mut near = |_: u32, s: &mut Scheduled| {
            *s = Scheduled {
                t_min: 100,
                t_max: 250,
                scale: 0.0,
            };
            true
        };
        let mut slow =
            |_: &mut ObjectScheduler, _: u32, _: u32| fake_clock.set(fake_clock.get() + 4.0);
        let first = busy.update(16, &mut near, &mut slow);
        let load_after_one = busy.load();
        let mut total = first;
        let mut steps = 1;
        let mut time = 32;
        while total < 30 && steps < 100 {
            total += busy.update(time, &mut near, &mut slow);
            time += 16;
            steps += 1;
        }
        assert!(first == 3 && load_after_one > 10.0 && total == 30 && steps > 3 && steps <= 10);
        // The time allowed shrinks again while it keeps up (3 ms at least).
        for time in (10000..20000).step_by(16) {
            busy.update(time, &mut near, &mut |_, _, _| ());
        }
        assert!(busy.load() < 3.5);
    }

    #[test]
    fn a_step_one_object_at_a_time() {
        // The caller's own loop: the scheduler is free between two objects, so an
        // update can do anything with it.
        let mut scheduler = ObjectScheduler::new();
        scheduler.clock = Some(Box::new(|| 0.0));
        for id in 0..4 {
            scheduler.register(id, 0);
        }
        let mut order = Vec::new();
        scheduler.begin_step(50);
        while let Some((id, dt)) = scheduler.next_due(&mut |_, _| true) {
            order.push((id, dt));
            if id == 0 {
                scheduler.clear(); // everything goes, the object being updated too
                scheduler.register(9, 50);
            }
        }
        assert_eq!(scheduler.end_step(), 1);
        assert_eq!(order, [(0, 50)]);
        assert!(scheduler.count() == 1 && scheduler.registered(9) && !scheduler.registered(0));
    }
}
