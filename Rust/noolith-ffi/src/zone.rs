//! Anomalies and other zones through the C interface
//! (`noolith_data::game::anomaly`'s `Zone`: X-Ray's `CCustomZone` and its
//! kinds). Unreal's NoolithAnomalies.cpp and NoolithLevelActor.cpp place and
//! run them. X-Ray space.

use crate::combat::NoolithHit;
use crate::ini::NoolithIni;
use crate::{Kept, NoolithStr, guard};
use noolith_data::game::anomaly::{Zone, ZoneFrame, ZoneLiftKind, ZoneObject, zone_kind_of};
use noolith_data::game::server_entities::{ZoneSpawnState, read_zone_spawn_state};
use noolith_data::text::{lower, to_game_bytes};
use std::cell::RefCell;

/// A zone placed on the level.
pub struct NoolithZone {
    zone: RefCell<Zone>,
    spawn: ZoneSpawnState,
    kept: Kept,
    frame: RefCell<FrameStore>,
}

/// What the zone gives about itself.
#[repr(C)]
pub struct NoolithZoneInfo {
    /// One of `NOOLITH_ZONE_KIND_*`.
    pub kind: i32,
    /// One of `NOOLITH_ZONE_STATE_*`.
    pub state: i32,
    pub enabled: bool,
    pub is_on: bool,
    pub position: [f32; 3],
    /// Its shapes' bounding sphere.
    pub centre: [f32; 3],
    pub radius: f32,
    pub max_power: f32,
    /// Seconds since it was placed.
    pub time: f32,
    /// A visual zone's model (burning fuzz, rusty hair), with its idle and blowout
    /// cycles.
    pub visual: NoolithStr,
    pub startup_animation: NoolithStr,
    pub attack_animation: NoolithStr,
    /// What plays while it's on, and while it's off.
    pub idle_particles: NoolithStr,
    pub idle_sound: NoolithStr,
    pub disabled_particles: NoolithStr,
    pub disabled_sound: NoolithStr,
    /// The idle light's animation (lanims.xr), and the lights' height above its
    /// position.
    pub idle_light_animation: NoolithStr,
    pub light_height: f32,
}

/// An object near the zone this frame, as the front end sees it.
#[repr(C)]
pub struct NoolithZoneObject {
    pub id: u32,
    pub position: [f32; 3],
    pub centre: [f32; 3],
    pub radius: f32,
    pub mass: f32,
    pub speed: f32,
    pub creature: bool,
    pub alive: bool,
    pub actor: bool,
    pub artefact: bool,
    pub bolt: bool,
    /// True for a body the physics moves.
    pub physics: bool,
}

#[repr(C)]
pub struct NoolithZoneHit {
    pub id: u32,
    pub hit: NoolithHit,
}

#[repr(C)]
pub struct NoolithZonePull {
    pub id: u32,
    pub direction: [f32; 3],
    /// In m/s, added to a living creature's own this frame.
    pub velocity: f32,
    /// A body's push.
    pub impulse: f32,
}

#[repr(C)]
pub struct NoolithZoneLift {
    /// One of `NOOLITH_ZONE_LIFT_*`.
    pub kind: i32,
    pub id: u32,
    pub target: [f32; 3],
    pub strength: f32,
    /// In ms.
    pub time: u32,
    pub direction: [f32; 3],
    pub impulse: f32,
}

#[repr(C)]
pub struct NoolithZoneEffect {
    pub particles: NoolithStr,
    pub sound: NoolithStr,
    pub position: [f32; 3],
    /// 0 for at the place, otherwise on that object.
    pub object: u32,
}

#[repr(C)]
pub struct NoolithZoneObjectParticles {
    pub id: u32,
    pub particles: NoolithStr,
    /// False to stop them.
    pub start: bool,
}

#[repr(C)]
pub struct NoolithZoneArtefact {
    pub section: NoolithStr,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub impulse: f32,
    pub particles: NoolithStr,
    pub sound: NoolithStr,
}

#[repr(C)]
pub struct NoolithZoneGravity {
    pub id: u32,
    pub on: bool,
}

#[repr(C)]
pub struct NoolithZoneSpeedLimit {
    pub id: u32,
    /// In m/s.
    pub speed: f32,
}

/// What a zone did: lists that live in the zone until its next call that gives
/// a frame.
#[repr(C)]
pub struct NoolithZoneFrame {
    pub hits: *const NoolithZoneHit,
    pub hit_count: usize,
    pub pulls: *const NoolithZonePull,
    pub pull_count: usize,
    pub lifts: *const NoolithZoneLift,
    pub lift_count: usize,
    pub effects: *const NoolithZoneEffect,
    pub effect_count: usize,
    pub object_particles: *const NoolithZoneObjectParticles,
    pub object_particle_count: usize,
    pub artefacts: *const NoolithZoneArtefact,
    pub artefact_count: usize,
    pub gravity: *const NoolithZoneGravity,
    pub gravity_count: usize,
    pub speed_limits: *const NoolithZoneSpeedLimit,
    pub speed_limit_count: usize,
    pub entered: *const u32,
    pub entered_count: usize,
    pub left: *const u32,
    pub left_count: usize,
    /// A visual zone's model: the cycle to play now (empty to leave it as it is).
    pub animation: NoolithStr,
    /// True when it was switched on or off. Its idle particles, sound and light
    /// follow `enabled`.
    pub idle_changed: bool,
    /// The weather's wind while its blowout wind blows (-1 for no change).
    pub wind: f32,
    /// True when the wind goes back to what it was.
    pub wind_stopped: bool,
    pub blowout_light_started: bool,
    pub state_changed: bool,
}

/// The frame's lists and their text, kept for the front end.
#[derive(Default)]
struct FrameStore {
    text: Vec<Vec<u8>>,
    hits: Vec<NoolithZoneHit>,
    pulls: Vec<NoolithZonePull>,
    lifts: Vec<NoolithZoneLift>,
    effects: Vec<NoolithZoneEffect>,
    object_particles: Vec<NoolithZoneObjectParticles>,
    artefacts: Vec<NoolithZoneArtefact>,
    gravity: Vec<NoolithZoneGravity>,
    speed_limits: Vec<NoolithZoneSpeedLimit>,
    entered: Vec<u32>,
    left: Vec<u32>,
}

impl FrameStore {
    /// Keeps a game string. Its bytes don't move when the list of them grows.
    fn text(&mut self, text: &str) -> NoolithStr {
        self.text.push(to_game_bytes(text));
        NoolithStr::of(self.text.last().expect("just pushed"))
    }

    fn fill(&mut self, f: &ZoneFrame, out: &mut NoolithZoneFrame) {
        *self = FrameStore::default();
        for h in &f.hits {
            let bone = self.text(&h.hit.bone);
            let hit = NoolithHit {
                kind: h.hit.kind as i32,
                power: h.hit.power,
                impulse: h.hit.impulse,
                armor_piercing: h.hit.armor_piercing,
                bone,
                direction: h.hit.direction,
                who: h.hit.who,
                weapon: h.hit.weapon,
                aim_bullet: h.hit.aim_bullet,
                add_wound: h.hit.add_wound,
            };
            self.hits.push(NoolithZoneHit { id: h.id, hit });
        }
        self.pulls = f
            .pulls
            .iter()
            .map(|p| NoolithZonePull {
                id: p.id,
                direction: p.direction,
                velocity: p.velocity,
                impulse: p.impulse,
            })
            .collect();
        self.lifts = f
            .lifts
            .iter()
            .map(|l| NoolithZoneLift {
                kind: match l.kind {
                    ZoneLiftKind::Raise => 0,
                    ZoneLiftKind::Release => 1,
                    ZoneLiftKind::Throw => 2,
                },
                id: l.id,
                target: l.target,
                strength: l.strength,
                time: l.time,
                direction: l.direction,
                impulse: l.impulse,
            })
            .collect();
        for e in &f.effects {
            let (particles, sound) = (self.text(&e.particles), self.text(&e.sound));
            self.effects.push(NoolithZoneEffect {
                particles,
                sound,
                position: e.position,
                object: e.object,
            });
        }
        for p in &f.object_particles {
            let particles = self.text(&p.particles);
            self.object_particles.push(NoolithZoneObjectParticles {
                id: p.id,
                particles,
                start: p.start,
            });
        }
        for a in &f.artefacts {
            let (section, particles, sound) = (
                self.text(&a.section),
                self.text(&a.particles),
                self.text(&a.sound),
            );
            self.artefacts.push(NoolithZoneArtefact {
                section,
                position: a.position,
                direction: a.direction,
                impulse: a.impulse,
                particles,
                sound,
            });
        }
        self.gravity = f
            .gravity
            .iter()
            .map(|g| NoolithZoneGravity { id: g.id, on: g.on })
            .collect();
        self.speed_limits = f
            .speed_limits
            .iter()
            .map(|s| NoolithZoneSpeedLimit {
                id: s.id,
                speed: s.speed,
            })
            .collect();
        self.entered = f.entered.clone();
        self.left = f.left.clone();
        let animation = self.text(&f.animation);
        fn list<T>(v: &[T]) -> (*const T, usize) {
            (
                if v.is_empty() {
                    std::ptr::null()
                } else {
                    v.as_ptr()
                },
                v.len(),
            )
        }
        let (hits, hit_count) = list(&self.hits);
        let (pulls, pull_count) = list(&self.pulls);
        let (lifts, lift_count) = list(&self.lifts);
        let (effects, effect_count) = list(&self.effects);
        let (object_particles, object_particle_count) = list(&self.object_particles);
        let (artefacts, artefact_count) = list(&self.artefacts);
        let (gravity, gravity_count) = list(&self.gravity);
        let (speed_limits, speed_limit_count) = list(&self.speed_limits);
        let (entered, entered_count) = list(&self.entered);
        let (left, left_count) = list(&self.left);
        *out = NoolithZoneFrame {
            hits,
            hit_count,
            pulls,
            pull_count,
            lifts,
            lift_count,
            effects,
            effect_count,
            object_particles,
            object_particle_count,
            artefacts,
            artefact_count,
            gravity,
            gravity_count,
            speed_limits,
            speed_limit_count,
            entered,
            entered_count,
            left,
            left_count,
            animation,
            idle_changed: f.idle_changed,
            wind: f.wind,
            wind_stopped: f.wind_stopped,
            blowout_light_started: f.blowout_light_started,
            state_changed: f.state_changed,
        };
    }
}

unsafe fn zone<'a>(handle: *const NoolithZone) -> Result<&'a NoolithZone, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no zone".to_string()) }
}

/// Runs something that makes a frame, and hands the frame out.
unsafe fn with_frame(
    handle: *const NoolithZone,
    out: *mut NoolithZoneFrame,
    f: impl FnOnce(&mut Zone, &mut ZoneFrame),
) -> Result<bool, String> {
    // SAFETY: the callers pass null or live handles and frames, as noolith.h asks.
    unsafe {
        let handle = zone(handle)?;
        let mut frame = ZoneFrame::default();
        f(&mut handle.zone.borrow_mut(), &mut frame);
        if let Some(out) = out.as_mut() {
            handle.frame.borrow_mut().fill(&frame, out);
        }
        Ok(true)
    }
}

/// Makes a zone from a level.spawn object. It takes the object's section in the
/// game's system.ltx (whose class says whether it is a zone: anomalies,
/// campfires, no-gravity zones), its spawn state and version (as
/// `NoolithSpawnObject` has them) and where it is (X-Ray position and
/// `o_Angle`). Returns null, with the reason, when the class isn't a zone's,
/// the state doesn't decode or has no shapes, or the section isn't a zone the
/// game can use.
///
/// # Safety
/// `system_ini` is a live handle; the strings as [`NoolithStr::bytes`];
/// `position` and `angles` are three readable floats each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_new(
    system_ini: *const NoolithIni,
    section: NoolithStr,
    spawn_state: NoolithStr,
    version: u16,
    position: *const f32,
    angles: *const f32,
) -> *mut NoolithZone {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let ini = &system_ini.as_ref().ok_or("no system.ltx")?.ini;
            if position.is_null() || angles.is_null() {
                return Err("no position".to_string());
            }
            let section = lower(&section.game());
            let class = ini.read_string(&section, "class").unwrap_or("");
            let (kind, entity) = zone_kind_of(class)
                .ok_or_else(|| format!("{section} isn't a zone (class {class})"))?;
            let mut spawn = ZoneSpawnState::default();
            if !read_zone_spawn_state(spawn_state.bytes(), version, entity, &mut spawn) {
                return Err(format!("{section}: its spawn state doesn't decode"));
            }
            let p: [f32; 3] = std::slice::from_raw_parts(position, 3)
                .try_into()
                .expect("three");
            let a: [f32; 3] = std::slice::from_raw_parts(angles, 3)
                .try_into()
                .expect("three");
            let mut zone = Zone::default();
            if !zone.setup(ini, &section, kind, &spawn, &p, &a) {
                return Err(format!(
                    "{section} isn't a zone the game can use (or it has no shapes)"
                ));
            }
            Ok(Box::into_raw(Box::new(NoolithZone {
                zone: RefCell::new(zone),
                spawn,
                kept: Kept::default(),
                frame: RefCell::default(),
            })))
        })
    }
}

/// Returns the zone kind of a section's class, as `noolith_zone_new` reads it:
/// such as "ZS_MBALD" or "Z_MINCER", in any case. One of `NOOLITH_ZONE_KIND_*`,
/// or -1 if the class isn't an anomaly's.
///
/// # Safety
/// `class_name` as [`NoolithStr::bytes`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_kind_of_class(class_name: NoolithStr) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            Ok(zone_kind_of(&class_name.game()).map_or(-1, |(kind, _)| kind as i32))
        })
    }
}

/// # Safety
/// `zone` is null or a handle from `noolith_zone_new`, not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_free(zone: *mut NoolithZone) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !zone.is_null() {
            drop(Box::from_raw(zone));
        }
    }
}

/// Writes what the zone is now. Its text lives in the zone until its next call
/// that gives text.
///
/// # Safety
/// `zone` is a live handle; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_info(
    handle: *const NoolithZone,
    out: *mut NoolithZoneInfo,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = zone(handle)?;
            let out = out.as_mut().ok_or("nowhere to put the zone")?;
            let z = handle.zone.borrow();
            let s = z.settings();
            let [
                visual,
                startup_animation,
                attack_animation,
                idle_particles,
                idle_sound,
                disabled_particles,
                disabled_sound,
                idle_light_animation,
            ] = handle.kept.keep([
                &handle.spawn.visual,
                z.startup_animation(),
                z.attack_animation(),
                &s.idle_particles,
                &s.idle_sound,
                &s.disabled_particles,
                &s.disabled_sound,
                &s.idle_light_animation,
            ]);
            *out = NoolithZoneInfo {
                kind: s.kind as i32,
                state: z.state() as i32,
                enabled: z.enabled(),
                is_on: z.is_on(),
                position: z.position(),
                centre: z.centre(),
                radius: z.radius(),
                max_power: z.max_power(),
                time: z.time(),
                visual,
                startup_animation,
                attack_animation,
                idle_particles,
                idle_sound,
                disabled_particles,
                disabled_sound,
                idle_light_animation,
                light_height: s.light_height,
            };
            Ok(true)
        })
    }
}

/// Runs a frame of the zone: `dt` seconds, the objects near it (those touching
/// it count) and the camera (for the wind and the effector). What it did goes
/// into `out`.
///
/// # Safety
/// `zone` is a live handle; `nearby` is `nearby_count` readable objects, or
/// null for none; `camera` is three readable floats; `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_update(
    handle: *const NoolithZone,
    delta_seconds: f32,
    nearby: *const NoolithZoneObject,
    nearby_count: usize,
    camera: *const f32,
    out: *mut NoolithZoneFrame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let objects: Vec<ZoneObject> = if nearby.is_null() {
                &[]
            } else {
                std::slice::from_raw_parts(nearby, nearby_count)
            }
            .iter()
            .map(|o| ZoneObject {
                id: o.id,
                position: o.position,
                centre: o.centre,
                radius: o.radius,
                mass: o.mass,
                speed: o.speed,
                creature: o.creature,
                alive: o.alive,
                actor: o.actor,
                artefact: o.artefact,
                bolt: o.bolt,
                physics: o.physics,
            })
            .collect();
            let camera: [f32; 3] = if camera.is_null() {
                [0.0; 3]
            } else {
                std::slice::from_raw_parts(camera, 3)
                    .try_into()
                    .expect("three")
            };
            with_frame(handle, out, |z, frame| {
                z.update(delta_seconds, &objects, &camera, frame)
            })
        })
    }
}

/// A bullet went through it at a point. Its entrance particles and sound there
/// go into `out`.
///
/// # Safety
/// `zone` is a live handle; `point` is three readable floats; `out` is null or
/// writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_bullet_hit(
    handle: *const NoolithZone,
    point: *const f32,
    out: *mut NoolithZoneFrame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            if point.is_null() {
                return Err("no point".to_string());
            }
            let p: [f32; 3] = std::slice::from_raw_parts(point, 3)
                .try_into()
                .expect("three");
            with_frame(handle, out, |z, frame| z.bullet_hit(&p, frame))
        })
    }
}

/// Switches it on or off (as the scripts do). What that does goes into `out`.
///
/// # Safety
/// `zone` is a live handle; `out` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_turn(
    handle: *const NoolithZone,
    on: bool,
    out: *mut NoolithZoneFrame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            with_frame(handle, out, |z, frame| {
                if on {
                    z.turn_on(frame)
                } else {
                    z.turn_off(frame)
                }
            })
        })
    }
}

/// Writes the flash at a blowout: its colour (already faded) and range in
/// metres, at the position plus the light's height. Returns false if it's out.
///
/// # Safety
/// `zone` is a live handle or null; `color` is three writable floats or null;
/// `range` is null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_blowout_light(
    handle: *const NoolithZone,
    color: *mut f32,
    range: *mut f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(handle) = handle.as_ref() else {
                return Ok(false);
            };
            let Some((c, r)) = handle.zone.borrow().blowout_light() else {
                return Ok(false);
            };
            if !color.is_null() {
                std::slice::from_raw_parts_mut(color, 3).copy_from_slice(&c);
            }
            if let Some(range) = range.as_mut() {
                *range = r;
            }
            Ok(true)
        })
    }
}

/// Writes the idle light's range this frame in metres (a new one is drawn each
/// time it is asked for), and its height above the position. Returns false if
/// it has none or it's off. Its colour comes from its light animation.
///
/// # Safety
/// `zone` is a live handle or null; `range` and `height` are null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_idle_light(
    handle: *const NoolithZone,
    range: *mut f32,
    height: *mut f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(handle) = handle.as_ref() else {
                return Ok(false);
            };
            let Some((r, h)) = handle.zone.borrow().idle_light() else {
                return Ok(false);
            };
            if let Some(range) = range.as_mut() {
                *range = r;
            }
            if let Some(height) = height.as_mut() {
                *height = h;
            }
            Ok(true)
        })
    }
}

/// Returns how much the camera's effector shows, from 0 (off) to 1, less the
/// outfit's protection from the zone's hit type.
///
/// # Safety
/// `zone` is a live handle or null; `camera` is three readable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_effector_factor(
    handle: *const NoolithZone,
    camera: *const f32,
    protection: f32,
) -> f32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0.0, || {
            let (Some(handle), false) = (handle.as_ref(), camera.is_null()) else {
                return Ok(0.0);
            };
            let c: [f32; 3] = std::slice::from_raw_parts(camera, 3)
                .try_into()
                .expect("three");
            Ok(handle.zone.borrow().effector_factor(&c, protection))
        })
    }
}

/// Returns a campfire's fire, from 0 to 1, fading in over three seconds once it
/// is lit.
///
/// # Safety
/// `zone` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_zone_campfire_fade(handle: *const NoolithZone) -> f32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0.0, || {
            Ok(handle
                .as_ref()
                .map_or(0.0, |h| h.zone.borrow().campfire_fade()))
        })
    }
}
