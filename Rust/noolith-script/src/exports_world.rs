//! World entities, physics, lamps, campfires, artefacts, helicopters, camera
//! effectors, hits, and scripted monster actions exposed on `game_object` and
//! `level`.

use crate::alife::Arg;
use crate::engine::{Core, LogLevel, SoundPlay};
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_objects::{ObjectHandle, this, this_core};
use crate::ffi::*;
use crate::game_object::{GameObject, ObjectRef};
use crate::math::Fvector;
use crate::server_objects::Kind;
use crate::state::{Lua, Stack, Value};
use noolith_data::anm::{CameraEffectors, CameraPose, ObjectMotion};
use noolith_data::cpp::{f64_to_i32, f64_to_u32};
use noolith_data::game::shapes::RestrictorShapes;
use noolith_data::ini::Ini;
use noolith_data::text::lower;
use std::collections::BTreeMap;
use std::f32::consts::FRAC_PI_2;
use std::ffi::c_int;
use std::rc::Rc;

/// Per-object runtime state for world props, zones, doors, helicopters, and
/// scripted monster control.
#[derive(Clone, Debug)]
pub struct WorldObjectState {
    /// Registry references `(function, object)` for `set_fastcall`.
    pub fastcall: Option<(c_int, c_int)>,
    pub anomaly_enabled: bool,
    pub anomaly_power: f32,
    pub level_changer_enabled: bool,
    pub level_changer_invitation: String,
    pub nonscript_usable: bool,
    pub lamp_on: bool,
    pub campfire_on: bool,
    pub artefact_visible: bool,
    pub artefact_path: Option<(String, u32, Fvector)>,
    pub const_force: Option<(Fvector, f32, i32)>,
    /// Active particle handles keyed by bone/slot name (`start_particles`).
    pub particles: BTreeMap<String, u32>,
    /// Hinged or sliding door angle (`0.0` closed .. `joint_limits.1` open).
    pub door_angle: f32,
    pub joint_limits: (f32, f32),
    pub joint_max_force: f32,
    pub joint_velocity: f32,
    pub physics_fixed: bool,
    pub physics_frozen: bool,
    pub physics_breakable: bool,
    pub physics_breaking: bool,
    pub break_blocked: bool,
    pub door_ignore_dynamics: bool,
    pub door_open: bool,
    pub door_locked_for_npc: bool,
    pub door_registered_for_npc: bool,
    /// Animated physics object playback (`bind_door_labx8`, `CPhysicObject`).
    pub anim_speed: f32,
    pub anim_time: f32,
    pub anim_duration: f32,
    pub cycle_anim: String,
    pub bones_sound_playing: bool,
    pub heli: Box<HelicopterState>,
    pub car: Box<CarState>,
    pub trader_global_anim_ms: u32,
    pub trader_head_anim_ms: u32,
    pub trader_sound_ms: u32,
    pub trader_ext_sound: u32,
    // Monster & stalker script-control state.
    pub script_controlled: bool,
    pub script_name: String,
    pub monster_actions: Vec<EntityAction>,
    pub home: Option<MonsterHome>,
    pub manual_invisibility: bool,
    pub invisible: bool,
    pub visibility_state: i32,
    pub stand_sleep: bool,
    pub override_animation: String,
    pub alien_control: bool,
    pub panic_threshold: f32,
    pub actor_ignore: bool,
    pub force_gravi_attack: bool,
    pub force_anti_aim: bool,
    pub sniper_fire_mode: bool,
    pub visual_memory_enabled: bool,
    pub hit_marks_disabled: bool,
    pub death_time_ms: u32,
    pub last_hit_who: u16,
    pub last_hit_time: u32,
    pub last_hit_dir: Fvector,
    pub anomaly: Box<crate::exports_anomaly::AnomalyObjectState>,
}

impl Default for WorldObjectState {
    fn default() -> Self {
        Self {
            fastcall: None,
            anomaly_enabled: true,
            anomaly_power: 1.0,
            level_changer_enabled: true,
            level_changer_invitation: String::new(),
            nonscript_usable: true,
            lamp_on: true,
            campfire_on: true,
            artefact_visible: true,
            artefact_path: None,
            const_force: None,
            particles: BTreeMap::new(),
            door_angle: 0.0,
            joint_limits: (0.0, FRAC_PI_2),
            joint_max_force: 0.0,
            joint_velocity: 0.0,
            physics_fixed: true,
            physics_frozen: false,
            physics_breakable: false,
            physics_breaking: false,
            break_blocked: false,
            door_ignore_dynamics: false,
            door_open: false,
            door_locked_for_npc: false,
            door_registered_for_npc: false,
            anim_speed: 0.0,
            anim_time: 0.0,
            anim_duration: 3.0,
            cycle_anim: String::new(),
            bones_sound_playing: false,
            heli: Box::default(),
            car: Box::default(),
            trader_global_anim_ms: 0,
            trader_head_anim_ms: 0,
            trader_sound_ms: 0,
            trader_ext_sound: 0,
            script_controlled: false,
            script_name: String::new(),
            monster_actions: Vec::new(),
            home: None,
            manual_invisibility: false,
            invisible: false,
            visibility_state: 2,
            stand_sleep: false,
            override_animation: String::new(),
            alien_control: false,
            panic_threshold: 0.0,
            actor_ignore: false,
            force_gravi_attack: false,
            force_anti_aim: false,
            sniper_fire_mode: false,
            visual_memory_enabled: true,
            hit_marks_disabled: false,
            death_time_ms: 0,
            last_hit_who: 0xFFFF,
            last_hit_time: 0,
            last_hit_dir: Fvector::default(),
            anomaly: Box::default(),
        }
    }
}

/// `CHelicopter` flight, patrol, and combat state.
#[derive(Clone, Debug)]
pub struct HelicopterState {
    pub health: f32,
    pub state: i32,
    pub velocity: Fvector,
    pub max_velocity: f32,
    pub speed_in_dest_point: f32,
    pub linear_acc_fw: f32,
    pub linear_acc_bw: f32,
    pub dest_position: Option<Fvector>,
    pub look_point: Option<Fvector>,
    pub patrol_path: String,
    pub patrol_index: usize,
    pub round_center: Option<(Fvector, f32, bool)>,
    pub enemy_id: u16,
    pub enemy_pos: Option<Fvector>,
    pub next_fire_ms: u32,
    pub lighting: bool,
    pub engine_sound: bool,
    pub flame: bool,
    pub exploded: bool,
    pub immortal: bool,
    pub use_fire_trail: bool,
    pub fire_trail_length: f32,
    pub use_rocket_on_attack: bool,
    pub use_mgun_on_attack: bool,
    pub min_mgun_dist: f32,
    pub max_mgun_dist: f32,
    pub min_rocket_dist: f32,
    pub max_rocket_dist: f32,
    pub time_between_rocket_attack: f32,
    pub syncronize_rocket: bool,
    pub barrel_dir_tolerance: f32,
}

impl Default for HelicopterState {
    fn default() -> Self {
        Self {
            health: 1.0,
            state: 0,
            velocity: Fvector::default(),
            max_velocity: 30.0,
            speed_in_dest_point: 0.0,
            linear_acc_fw: 6.0,
            linear_acc_bw: 4.0,
            dest_position: None,
            look_point: None,
            patrol_path: String::new(),
            patrol_index: 0,
            round_center: None,
            enemy_id: 0xFFFF,
            enemy_pos: None,
            next_fire_ms: 0,
            lighting: false,
            engine_sound: true,
            flame: false,
            exploded: false,
            immortal: false,
            use_fire_trail: false,
            fire_trail_length: 0.0,
            use_rocket_on_attack: true,
            use_mgun_on_attack: true,
            min_mgun_dist: 15.0,
            max_mgun_dist: 150.0,
            min_rocket_dist: 30.0,
            max_rocket_dist: 200.0,
            time_between_rocket_attack: 2500.0,
            syncronize_rocket: false,
            barrel_dir_tolerance: 2.0,
        }
    }
}

/// `CMonsterHome` parameters (`set_home`).
#[derive(Clone, Debug, PartialEq)]
pub struct MonsterHome {
    pub path: String,
    pub min_radius: f32,
    pub max_radius: f32,
    pub aggressive: bool,
    pub middle_radius: f32,
}

/// A cross-level transition triggered by a `CSE_ALifeLevelChanger` or
/// `jump_to_level`.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelChange {
    pub changer_id: u16,
    pub dest_level: String,
    pub game_vertex_id: u16,
    pub level_vertex_id: u32,
    pub position: [f32; 3],
    pub angles: [f32; 3],
    pub silent: bool,
    pub invitation: String,
}

/// Active camera (`.anm`) and complex (`postprocess.ltx`) effectors.
#[derive(Default)]
pub struct EffectorStore {
    pub files: BTreeMap<String, Option<Rc<ObjectMotion>>>,
    pub playing: CameraEffectors,
    pub cam: BTreeMap<i32, CamEffector>,
    pub complex: BTreeMap<i32, ComplexEffector>,
}

#[derive(Clone, Debug)]
pub struct CamEffector {
    pub file: String,
    pub looped: bool,
    pub remaining_s: f32,
    pub callback: String,
    pub global_cam: bool,
    pub fov: f32,
}

#[derive(Clone, Debug)]
pub struct ComplexEffector {
    pub pp_id: Option<i32>,
    pub cam_id: Option<i32>,
    pub sound_handle: u32,
}

// ---- Wrapper handle classes ----

#[derive(Clone)]
pub struct CampfireHandle(pub ObjectRef);
impl ScriptClass for CampfireHandle {}

#[derive(Clone)]
pub struct ArtefactHandle(pub ObjectRef);
impl ScriptClass for ArtefactHandle {}

#[derive(Clone)]
pub struct HangingLampHandle(pub ObjectRef);
impl ScriptClass for HangingLampHandle {}

#[derive(Clone)]
pub struct PhysicsShellHandle(pub ObjectRef);
impl ScriptClass for PhysicsShellHandle {}

#[derive(Clone)]
pub struct PhysicsElementHandle(pub ObjectRef);
impl ScriptClass for PhysicsElementHandle {}

#[derive(Clone)]
pub struct PhysicsJointHandle(pub ObjectRef);
impl ScriptClass for PhysicsJointHandle {}

#[derive(Clone)]
pub struct PhysicObjectHandle(pub ObjectRef);
impl ScriptClass for PhysicObjectHandle {}

#[derive(Clone)]
pub struct HelicopterHandle(pub ObjectRef);
impl ScriptClass for HelicopterHandle {}

#[derive(Clone)]
pub struct CarHandle(pub ObjectRef);
impl ScriptClass for CarHandle {}

/// `CCar` driving, turret, fuel, and health state (`ph_car`).
#[derive(Clone, Debug)]
pub struct CarState {
    pub health: f32,
    pub fuel: f32,
    pub fuel_tank: f32,
    pub fuel_consumption: f32,
    pub wpn_active: bool,
    pub wpn_fire: bool,
    pub wpn_auto_fire: bool,
    pub desired_dir: Fvector,
    pub desired_pos: Option<Fvector>,
    pub explode_time: u32,
    pub exploded: bool,
    pub velocity: Fvector,
}

impl Default for CarState {
    fn default() -> Self {
        Self {
            health: 1.0,
            fuel: 50.0,
            fuel_tank: 80.0,
            fuel_consumption: 0.05,
            wpn_active: false,
            wpn_fire: false,
            wpn_auto_fire: false,
            desired_dir: Fvector::new(0.0, 0.0, 1.0),
            desired_pos: None,
            explode_time: 0,
            exploded: false,
            velocity: Fvector::default(),
        }
    }
}

/// `cover_point` (`CCoverPoint`).
#[derive(Clone, Debug, Default)]
pub struct CoverPoint {
    pub position: Fvector,
    pub level_vertex_id: u32,
    pub smart_cover: bool,
}
impl ScriptClass for CoverPoint {}

/// `hit` (`SHit` / `CScriptHit`).
#[derive(Clone, Default)]
pub struct ScriptHit {
    pub power: f32,
    pub direction: Fvector,
    pub draftsman: Option<ObjectRef>,
    pub bone_name: String,
    pub impulse: f32,
    pub hit_type: i32,
}
impl ScriptClass for ScriptHit {}

/// `move` (`CScriptMovementAction`).
#[derive(Clone, Debug, Default)]
pub struct MoveAction {
    pub body_state: i32,
    pub move_type: i32,
    pub path_type: i32,
    pub patrol_path: String,
    pub dest_position: Option<Fvector>,
    pub vertex_id: u32,
    pub target_id: u16,
    pub input_flags: i32,
    pub speed: f32,
}
impl ScriptClass for MoveAction {}

/// `anim` (`CScriptAnimationAction`).
#[derive(Clone, Debug, Default)]
pub struct AnimAction {
    pub anim_name: String,
    pub anim_type: i32,
}
impl ScriptClass for AnimAction {}

/// `look` (`CScriptWatchAction`).
#[derive(Clone, Debug, Default)]
pub struct LookAction {
    pub sight_type: i32,
    pub direction: Fvector,
    pub target_id: u16,
}
impl ScriptClass for LookAction {}

/// `object` (`CScriptObjectAction`).
#[derive(Clone, Debug, Default)]
pub struct ObjectItemAction {
    pub action_type: i32,
    pub item_name: String,
}
impl ScriptClass for ObjectItemAction {}

/// `cond` (`CScriptActionCondition`).
#[derive(Clone, Debug, Default)]
pub struct ActionCond {
    pub flags: i32,
    pub duration_ms: f64,
}
impl ScriptClass for ActionCond {}

/// `act` (`CScriptMonsterAction`).
#[derive(Clone, Debug, Default)]
pub struct MonsterAct {
    pub act_type: i32,
    pub target_id: u16,
}
impl ScriptClass for MonsterAct {}

/// `particle` (`CScriptParticleAction`).
#[derive(Clone, Debug, Default)]
pub struct ParticleAction {
    pub name: String,
    pub bone: String,
    pub looped: bool,
}
impl ScriptClass for ParticleAction {}

/// `sound` (`CScriptSoundAction`).
#[derive(Clone, Debug, Default)]
pub struct SoundAction {
    pub name: String,
    pub bone: String,
}
impl ScriptClass for SoundAction {}

/// `entity_action` (`CScriptEntityAction`).
#[derive(Clone, Debug, Default)]
pub struct EntityAction {
    pub movement: Option<MoveAction>,
    pub animation: Option<AnimAction>,
    pub watch: Option<LookAction>,
    pub object_action: Option<ObjectItemAction>,
    pub monster_act: Option<MonsterAct>,
    pub particle: Option<ParticleAction>,
    pub sound: Option<SoundAction>,
    pub condition: Option<ActionCond>,
    pub started_ms: u32,
    pub completed: bool,
}
impl ScriptClass for EntityAction {}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

fn int(stack: &Stack, index: i32) -> i32 {
    f64_to_i32(stack.number_lenient(index))
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

fn boolean(stack: &mut Stack, value: bool) -> Result<i32, String> {
    stack.push_bool(value);
    Ok(1)
}

fn text(stack: &mut Stack, value: &str) -> Result<i32, String> {
    stack.push(&Value::Str(value.to_string()));
    Ok(1)
}

fn nil(stack: &mut Stack) -> Result<i32, String> {
    stack.push(&Value::Nil);
    Ok(1)
}

fn nothing(_: &mut Stack) -> Result<i32, String> {
    Ok(0)
}

macro_rules! f {
    ($body:expr_2021) => {
        (|s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }) as crate::state::RustFunction
    };
}

fn read<R>(stack: &Stack, f: impl FnOnce(&GameObject) -> R) -> Result<R, String> {
    let object = this(stack)?;
    let object = object.try_borrow().map_err(q)?;
    Ok(f(&object))
}

fn write(stack: &Stack, f: impl FnOnce(&mut GameObject)) -> Result<i32, String> {
    let object = this(stack)?;
    let mut object = object.try_borrow_mut().map_err(q)?;
    f(&mut object);
    Ok(0)
}

fn object_arg(stack: &Stack, index: i32) -> Option<ObjectRef> {
    stack.with(index, |h: &ObjectHandle| h.0.clone()).ok()
}

// ---- Lifecycle & per-frame simulation hooks ----

/// Snapshot of an online scripted physics prop, door, button, or hanging lamp
/// for synchronizing visual and physical entities in the front end.
#[derive(Clone, Debug)]
pub struct WorldPropSync {
    pub id: u16,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub door_controlled: bool,
    pub door_angle: f32,
    pub physics_fixed: bool,
    pub break_blocked: bool,
    pub anim_active: bool,
    pub anim_time: f32,
    pub anim_duration: f32,
    pub cycle_anim: String,
    pub lamp_on: bool,
    pub moved: bool,
}

/// Snapshot of an online `CHelicopter` (`Kind::Helicopter`) on the level.
#[derive(Clone, Debug)]
pub struct OnlineHelicopter {
    pub id: u16,
    pub visual: String,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub velocity: [f32; 3],
    pub engine_sound: bool,
    pub lighting: bool,
    pub flame: bool,
    pub dead: bool,
}

/// Snapshot of an online anomalous zone or campfire (`Kind::CustomZone` and
/// subclasses) for synchronizing `enable_anomaly` / `disable_anomaly` and
/// `CZoneCampfire:turn_on` / `turn_off`.
#[derive(Clone, Debug)]
pub struct WorldZoneSync {
    pub id: u16,
    pub spawn_position: [f32; 3],
    pub anomaly_enabled: bool,
    pub anomaly_power: f32,
    pub campfire_on: bool,
}

impl Core {
    /// Returns snapshots of online scripted world props (doors, buttons, Lab X8
    /// animated doors, hanging lamps, and moving flares) on the current level.
    pub fn world_prop_syncs(&self) -> Vec<WorldPropSync> {
        let Some(alife) = self.alife() else {
            return Vec::new();
        };
        let Ok(objects) = self.objects.try_borrow() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&id, obj) in objects.iter() {
            if id == 0 {
                continue;
            }
            let Some(server) = alife.object(id) else {
                continue;
            };
            let Ok(so) = server.try_borrow() else {
                continue;
            };
            if so.kind.is(Kind::Creature)
                || so.kind.is(Kind::Group)
                || so.kind.is(Kind::Helicopter)
                || so.parent_id != 0xFFFF
            {
                continue;
            }
            let is_prop = matches!(
                so.kind,
                Kind::Physic | Kind::Breakable | Kind::Lamp | Kind::DynamicVisual
            );
            let Ok(lo) = obj.try_borrow() else {
                continue;
            };
            let door_controlled =
                lo.world.door_registered_for_npc || lo.world.joint_max_force > 0.0;
            let anim_active = lo.world.anim_speed != 0.0 || lo.world.anim_time > 0.0;
            if !is_prop
                && !door_controlled
                && !anim_active
                && lo.world.cycle_anim.is_empty()
                && lo.world.const_force.is_none()
            {
                continue;
            }
            out.push(WorldPropSync {
                id,
                position: lo.desc.position,
                direction: lo.desc.direction,
                door_controlled,
                door_angle: lo.world.door_angle,
                physics_fixed: lo.world.physics_fixed,
                break_blocked: lo.world.break_blocked,
                anim_active,
                anim_time: lo.world.anim_time,
                anim_duration: lo.world.anim_duration.max(0.1),
                cycle_anim: lo.world.cycle_anim.clone(),
                lamp_on: lo.world.lamp_on,
                moved: lo.world.const_force.is_some(),
            });
        }
        out
    }

    /// Updates `physics_element:is_breakable`, `physics_shell:is_breakable`,
    /// and `physics_shell:is_breaking` for an online world physics object.
    pub fn set_world_physics_break_state(&self, id: u16, breakable: bool, breaking: bool) {
        if let Some(obj) = self.find_object(id)
            && let Ok(mut o) = obj.try_borrow_mut()
        {
            o.world.physics_breakable = breakable;
            o.world.physics_breaking = breaking;
        }
    }

    /// Dispatches `callback.hit` and (when `destroyed`) `callback.death` on an
    /// online world prop or destroyable crate (`bind_physic_object.script`), so
    /// `[ph_on_hit]` and `[drop_box]` (`xr_box.ph_item_box:spawn_items`) run.
    pub fn damage_world_object(
        &self,
        id: u16,
        amount: f32,
        dir: [f32; 3],
        who: u16,
        destroyed: bool,
    ) {
        let Some(object) = self.find_object(id) else {
            return;
        };
        let who_obj = (who != 0xFFFF).then(|| self.find_object(who)).flatten();
        let hit_cb = self.script_callback_id("hit");
        if hit_cb >= 0 && object.try_borrow().is_ok_and(|o| o.has_callback(hit_cb)) {
            let dir_vec = Fvector::new(dir[0], dir[1], dir[2]);
            let push_dir = || {
                let _ = Stack { l: self.state() }.push_object(dir_vec);
            };
            self.object_callback(
                &object,
                hit_cb,
                &[
                    Arg::GameObject(Some(&object)),
                    Arg::Number(f64::from(amount)),
                    Arg::Push(&push_dir),
                    Arg::GameObject(who_obj.as_ref()),
                    Arg::Number(0.0),
                ],
            );
        }
        if destroyed {
            if let Some(alife) = self.alife()
                && let Some(so) = alife.object(id)
            {
                so.borrow_mut().health = 0.0;
            }
            self.level_object_died(id, who);
        }
    }

    /// Returns snapshots of all online `CHelicopter` entities on the level.
    pub fn online_helicopters(&self) -> Vec<OnlineHelicopter> {
        let Some(alife) = self.alife() else {
            return Vec::new();
        };
        let Ok(objects) = self.objects.try_borrow() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&id, obj) in objects.iter() {
            if id == 0 {
                continue;
            }
            let Some(server) = alife.object(id) else {
                continue;
            };
            let Ok(so) = server.try_borrow() else {
                continue;
            };
            if !so.kind.is(Kind::Helicopter) {
                continue;
            }
            let Ok(lo) = obj.try_borrow() else {
                continue;
            };
            let h = &lo.world.heli;
            out.push(OnlineHelicopter {
                id,
                visual: so.visual_name.clone(),
                position: lo.desc.position,
                direction: lo.desc.direction,
                velocity: [h.velocity.x, h.velocity.y, h.velocity.z],
                engine_sound: h.engine_sound && h.state == 0,
                lighting: h.lighting && h.state == 0,
                flame: h.flame,
                dead: h.state != 0 || h.health <= 0.0,
            });
        }
        out
    }

    /// Returns snapshots of online anomalous zones and campfires on the level.
    pub fn world_zone_syncs(&self) -> Vec<WorldZoneSync> {
        let Some(alife) = self.alife() else {
            return Vec::new();
        };
        let Ok(objects) = self.objects.try_borrow() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (&id, obj) in objects.iter() {
            if id == 0 {
                continue;
            }
            let Some(server) = alife.object(id) else {
                continue;
            };
            let Ok(so) = server.try_borrow() else {
                continue;
            };
            if !so.kind.is(Kind::CustomZone) {
                continue;
            }
            let Ok(lo) = obj.try_borrow() else {
                continue;
            };
            out.push(WorldZoneSync {
                id,
                spawn_position: [so.position.x, so.position.y, so.position.z],
                anomaly_enabled: lo.world.anomaly_enabled,
                anomaly_power: lo.world.anomaly_power,
                campfire_on: lo.world.campfire_on,
            });
        }
        out
    }

    /// Drops any fastcall and world particles held on `object`.
    pub(crate) fn clear_world_state(&self, object: &ObjectRef) {
        let (fastcall, particles) = {
            let mut o = object.borrow_mut();
            (
                o.world.fastcall.take(),
                std::mem::take(&mut o.world.particles),
            )
        };
        if let Some((fn_ref, obj_ref)) = fastcall {
            let l = self.state();
            // SAFETY: references created in this engine's Lua registry.
            unsafe {
                luaL_unref(l, LUA_REGISTRYINDEX, fn_ref);
                if obj_ref != LUA_NOREF {
                    luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
                }
            }
        }
        for (_, handle) in particles {
            if handle != 0 {
                self.host().stop_particles(handle, false);
                self.host().remove_particles(handle);
            }
        }
    }

    /// Steps door joints, Lab X8 door animations, signal flares, helicopters,
    /// fastcalls, and camera effectors for `delta_ms`.
    pub(crate) fn update_world_objects(&self, delta_ms: u32) {
        let dt = (delta_ms as f32 / 1000.0).clamp(0.0, 0.25);
        let now_ms = self.host().time_global();
        let alife = self.alife();
        let spawn = self.spawn();
        let objects: Vec<ObjectRef> = self.objects.borrow().values().cloned().collect();
        let mut anim_ended: Vec<ObjectRef> = Vec::new();
        let mut trader_global_ended: Vec<ObjectRef> = Vec::new();
        let mut trader_head_ended: Vec<ObjectRef> = Vec::new();
        let mut trader_snd_ended: Vec<ObjectRef> = Vec::new();
        let mut heli_points: Vec<(ObjectRef, f32, Fvector, i32)> = Vec::new();
        let mut heli_shots: Vec<(u16, Fvector, u16, Fvector)> = Vec::new();

        for object in &objects {
            if dt > 0.0
                && let Ok(mut o) = object.try_borrow_mut()
            {
                let obj_id = o.desc.id;
                if !o.world.physics_frozen && o.world.joint_max_force > 0.0 {
                    let (lo, hi) = o.world.joint_limits;
                    // In X-Ray ODE (`ph_door.script`), negative velocity opens toward `hi_limits`
                    // and positive velocity closes toward `low_limits`.
                    let delta = -o.world.joint_velocity * dt;
                    if delta != 0.0 {
                        o.world.door_angle = (o.world.door_angle + delta).clamp(lo, hi);
                    }
                }
                if o.world.anim_speed != 0.0 {
                    let dur = o.world.anim_duration.max(0.25);
                    let next = o.world.anim_time + o.world.anim_speed * dt;
                    if o.world.anim_speed > 0.0 && next >= dur {
                        o.world.anim_time = dur;
                        o.world.anim_speed = 0.0;
                        anim_ended.push(object.clone());
                    } else if o.world.anim_speed < 0.0 && next <= 0.0 {
                        o.world.anim_time = 0.0;
                        o.world.anim_speed = 0.0;
                        anim_ended.push(object.clone());
                    } else {
                        o.world.anim_time = next.clamp(0.0, dur);
                    }
                }
                if let Some((dir, force, rem_ms)) = o.world.const_force {
                    let speed = (force / 20.0).clamp(-40.0, 40.0);
                    o.desc.position[0] += dir.x * speed * dt;
                    o.desc.position[1] += dir.y * speed * dt;
                    o.desc.position[2] += dir.z * speed * dt;
                    if let Some(server) = alife.as_ref().and_then(|a| a.object(obj_id))
                        && let Ok(mut s) = server.try_borrow_mut()
                    {
                        s.position = Fvector::new(
                            o.desc.position[0],
                            o.desc.position[1],
                            o.desc.position[2],
                        );
                    }
                    let left = rem_ms - delta_ms as i32;
                    o.world.const_force = (left > 0).then_some((dir, force, left));
                }
                if let Some((ref path_name, mut idx, force)) = o.world.artefact_path.clone()
                    && let Some(patrol) = spawn
                        .as_ref()
                        .and_then(|sp| sp.patrols().get(path_name))
                        .filter(|p| !p.points.is_empty())
                {
                    let cur_idx = idx as usize % patrol.points.len();
                    let pt = patrol.points[cur_idx].position;
                    let wp = Fvector::new(pt[0], pt[1] + 0.35, pt[2]);
                    let cur =
                        Fvector::new(o.desc.position[0], o.desc.position[1], o.desc.position[2]);
                    let to_wp = wp - cur;
                    let dist = to_wp.magnitude();
                    let speed = (force.x.abs().max(force.z.abs()) / 60.0).clamp(1.5, 6.0);
                    let step = speed * dt;
                    let next_pos = if dist <= 0.25 || step >= dist {
                        idx = ((cur_idx + 1) % patrol.points.len()) as u32;
                        wp
                    } else {
                        cur.mad(to_wp.normalize_safe(), step)
                    };
                    o.desc.position = [next_pos.x, next_pos.y, next_pos.z];
                    if let Some((_, stored_idx, _)) = &mut o.world.artefact_path {
                        *stored_idx = idx;
                    }
                    if let Some(server) = alife.as_ref().and_then(|a| a.object(obj_id))
                        && let Ok(mut s) = server.try_borrow_mut()
                    {
                        s.position = next_pos;
                    }
                }

                let is_heli = o.world.heli.state != 0
                    || o.world.heli.dest_position.is_some()
                    || !o.world.heli.patrol_path.is_empty()
                    || o.world.heli.round_center.is_some()
                    || o.world.heli.enemy_id != 0xFFFF
                    || o.world.heli.enemy_pos.is_some()
                    || o.world.heli.look_point.is_some();
                if is_heli {
                    let mut pos =
                        Fvector::new(o.desc.position[0], o.desc.position[1], o.desc.position[2]);
                    let mut moved = false;
                    if o.world.heli.state != 0 {
                        if pos.y > 0.0 {
                            o.world.heli.velocity.y =
                                (o.world.heli.velocity.y - 9.8 * dt).max(-45.0);
                            pos = pos.mad(o.world.heli.velocity, dt);
                            if pos.y <= 0.0 {
                                pos.y = 0.0;
                                o.world.heli.velocity = Fvector::default();
                            }
                            moved = true;
                        }
                    } else if let Some(dest) = o.world.heli.dest_position {
                        let to_dest = dest - pos;
                        let dist = to_dest.magnitude();
                        let max_v = o.world.heli.max_velocity.max(1.0);
                        let acc_fw = o.world.heli.linear_acc_fw.abs().max(2.0);
                        let cur_v = o.world.heli.velocity.magnitude();
                        let next_v = (cur_v + acc_fw * dt).min(max_v).max(2.0);
                        let step = next_v * dt;
                        if dist <= 1.0 || step >= dist {
                            pos = dest;
                            let end_v = o.world.heli.speed_in_dest_point.max(0.0);
                            let dir = to_dest.normalize_safe();
                            o.world.heli.velocity =
                                Fvector::new(dir.x * end_v, dir.y * end_v, dir.z * end_v);
                            o.world.heli.dest_position = None;
                            heli_points.push((object.clone(), 0.0, pos, -1));
                        } else {
                            let dir = to_dest.normalize_safe();
                            o.world.heli.velocity =
                                Fvector::new(dir.x * next_v, dir.y * next_v, dir.z * next_v);
                            pos = pos.mad(dir, step);
                        }
                        moved = true;
                    } else if !o.world.heli.patrol_path.is_empty() {
                        if let Some(patrol) = spawn
                            .as_ref()
                            .and_then(|sp| sp.patrols().get(&o.world.heli.patrol_path))
                            .filter(|p| !p.points.is_empty())
                        {
                            let idx = o.world.heli.patrol_index % patrol.points.len();
                            let pt = patrol.points[idx].position;
                            let wp = Fvector::new(pt[0], pt[1], pt[2]);
                            let to_wp = wp - pos;
                            let dist = to_wp.magnitude();
                            let speed = o.world.heli.max_velocity.max(5.0);
                            let step = speed * dt;
                            if dist <= 1.5 || step >= dist {
                                pos = wp;
                                o.world.heli.patrol_index = (idx + 1) % patrol.points.len();
                                heli_points.push((object.clone(), 0.0, pos, idx as i32));
                            } else {
                                let dir = to_wp.normalize_safe();
                                o.world.heli.velocity =
                                    Fvector::new(dir.x * speed, dir.y * speed, dir.z * speed);
                                pos = pos.mad(dir, step);
                            }
                            moved = true;
                        }
                    } else if let Some((center, radius, cw)) = o.world.heli.round_center {
                        let r = radius.max(5.0);
                        let speed = o.world.heli.max_velocity.max(5.0);
                        let rel_x = pos.x - center.x;
                        let rel_z = pos.z - center.z;
                        let angle =
                            rel_z.atan2(rel_x) + (if cw { -1.0 } else { 1.0 }) * (speed / r) * dt;
                        let next_pos = Fvector::new(
                            center.x + angle.cos() * r,
                            center.y,
                            center.z + angle.sin() * r,
                        );
                        let vel = (next_pos - pos).normalize_safe();
                        o.world.heli.velocity =
                            Fvector::new(vel.x * speed, vel.y * speed, vel.z * speed);
                        pos = next_pos;
                        moved = true;
                    }

                    let look_dir = o
                        .world
                        .heli
                        .look_point
                        .map(|lp| Fvector::new(lp.x - pos.x, 0.0, lp.z - pos.z))
                        .filter(|d| d.square_magnitude() > 1e-3)
                        .or_else(|| {
                            let v = o.world.heli.velocity;
                            let h = Fvector::new(v.x, 0.0, v.z);
                            (h.square_magnitude() > 1e-3).then_some(h)
                        });
                    if let Some(d) = look_dir {
                        let dn = d.normalize();
                        o.desc.direction = [dn.x, 0.0, dn.z];
                    }
                    if moved {
                        o.desc.position = [pos.x, pos.y, pos.z];
                        if let Some(server) = alife.as_ref().and_then(|a| a.object(obj_id))
                            && let Ok(mut s) = server.try_borrow_mut()
                        {
                            s.position = pos;
                            s.angle.y = (-o.desc.direction[0]).atan2(o.desc.direction[2]);
                        }
                    }
                    if o.world.heli.state == 0
                        && o.world.heli.use_mgun_on_attack
                        && now_ms >= o.world.heli.next_fire_ms
                        && (o.world.heli.enemy_id != 0xFFFF || o.world.heli.enemy_pos.is_some())
                    {
                        o.world.heli.next_fire_ms = now_ms.wrapping_add(250);
                        heli_shots.push((
                            obj_id,
                            pos,
                            o.world.heli.enemy_id,
                            o.world.heli.enemy_pos.unwrap_or_default(),
                        ));
                    }
                }

                // Keep moving particles attached to the object's position.
                let pos = o.desc.position;
                for &handle in o.world.particles.values() {
                    if handle != 0 {
                        self.host().move_particles(handle, pos);
                    }
                }
                if o.world.trader_global_anim_ms != 0 && now_ms >= o.world.trader_global_anim_ms {
                    o.world.trader_global_anim_ms = 0;
                    trader_global_ended.push(object.clone());
                }
                if o.world.trader_head_anim_ms != 0 && now_ms >= o.world.trader_head_anim_ms {
                    o.world.trader_head_anim_ms = 0;
                    trader_head_ended.push(object.clone());
                }
                if o.world.trader_sound_ms != 0 && now_ms >= o.world.trader_sound_ms {
                    o.world.trader_sound_ms = 0;
                    trader_snd_ended.push(object.clone());
                }
            }
            let fastcall = object.try_borrow().ok().and_then(|o| o.world.fastcall);
            if let Some((fn_ref, obj_ref)) = fastcall {
                let l = self.state();
                // SAFETY: `l` is the engine's state; `fn_ref` and `obj_ref` are live registry refs.
                let finished = unsafe {
                    let top = lua_gettop(l);
                    lua_pushcclosure(l, crate::engine::traceback, 0);
                    lua_rawgeti(l, LUA_REGISTRYINDEX, fn_ref);
                    let argc = if obj_ref != LUA_NOREF {
                        lua_rawgeti(l, LUA_REGISTRYINDEX, obj_ref);
                        1
                    } else {
                        self.push_game_object(object);
                        1
                    };
                    let done = if lua_pcall(l, argc, 1, top + 1) != 0 {
                        let error = Stack { l }.string_lenient(-1);
                        self.log(
                            LogLevel::Error,
                            &format!("The fastcall of {}: {error}", object.borrow().desc.name),
                        );
                        true
                    } else {
                        lua_toboolean(l, -1) != 0
                    };
                    lua_settop(l, top);
                    done
                };
                if finished
                    && let Ok(mut o) = object.try_borrow_mut()
                    && o.world.fastcall == Some((fn_ref, obj_ref))
                {
                    o.world.fastcall = None;
                    let l = self.state();
                    // SAFETY: releasing the registry references removed above.
                    unsafe {
                        luaL_unref(l, LUA_REGISTRYINDEX, fn_ref);
                        if obj_ref != LUA_NOREF {
                            luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
                        }
                    }
                }
            }
        }

        if !anim_ended.is_empty() {
            let script_anim_cb = self.script_callback_id("script_animation");
            if script_anim_cb >= 0 {
                for obj in anim_ended {
                    if obj
                        .try_borrow()
                        .is_ok_and(|o| o.has_callback(script_anim_cb))
                    {
                        self.object_callback(
                            &obj,
                            script_anim_cb,
                            &[Arg::Bool(true), Arg::Number(0.0)],
                        );
                    }
                }
            }
        }
        for (cb_name, list) in [
            ("trader_global_anim_request", trader_global_ended),
            ("trader_head_anim_request", trader_head_ended),
            ("trader_sound_end", trader_snd_ended),
        ] {
            if list.is_empty() {
                continue;
            }
            let cb_id = self.script_callback_id(cb_name);
            if cb_id >= 0 {
                for obj in list {
                    if obj.try_borrow().is_ok_and(|o| o.has_callback(cb_id)) {
                        self.object_callback(&obj, cb_id, &[]);
                    }
                }
            }
        }

        if !heli_points.is_empty() {
            let heli_pt_cb = self.script_callback_id("helicopter_on_point");
            if heli_pt_cb >= 0 {
                for (obj, dist, pt, idx) in heli_points {
                    if obj.try_borrow().is_ok_and(|o| o.has_callback(heli_pt_cb)) {
                        let push_pt = || {
                            let _ = Stack { l: self.state() }.push_object(pt);
                        };
                        self.object_callback(
                            &obj,
                            heli_pt_cb,
                            &[
                                Arg::Number(f64::from(dist)),
                                Arg::Push(&push_pt),
                                Arg::Number(f64::from(idx)),
                            ],
                        );
                    }
                }
            }
        }

        for (heli_id, heli_pos, enemy_id, fallback_pos) in heli_shots {
            let target = if enemy_id != 0xFFFF {
                self.find_object(enemy_id)
                    .filter(|t| t.try_borrow().is_ok_and(|o| self.object_alive(&o)))
                    .and_then(|t| {
                        t.try_borrow()
                            .ok()
                            .map(|o| o.position() + Fvector::new(0.0, 1.0, 0.0))
                    })
            } else {
                Some(fallback_pos)
            };
            let Some(target_pos) = target else { continue };
            let (min_d, max_d) = self
                .find_object(heli_id)
                .and_then(|h| {
                    h.try_borrow()
                        .ok()
                        .map(|o| (o.world.heli.min_mgun_dist, o.world.heli.max_mgun_dist))
                })
                .unwrap_or((15.0, 150.0));
            let delta = target_pos - heli_pos;
            let dist = delta.magnitude();
            if dist < min_d || dist > max_d || dist <= 0.5 {
                continue;
            }
            let dir = delta.normalize();
            let shot = noolith_data::game::weapon::Shot {
                origin: [heli_pos.x, heli_pos.y - 1.2, heli_pos.z],
                direction: [dir.x, dir.y, dir.z],
                speed: 750.0,
                power: 0.35,
                impulse: 120.0,
                pierce: 1.5,
                air_resistance: 0.2,
                max_distance: max_d + 50.0,
                who: u32::from(heli_id),
                ..noolith_data::game::weapon::Shot::default()
            };
            self.npc_shots.borrow_mut().push((shot, heli_id));
            if !self.external_ballistics() && enemy_id == 0 {
                let hit = noolith_data::game::combat::Hit {
                    kind: noolith_data::game::combat::HitType::FireWound,
                    power: 0.12,
                    impulse: 60.0,
                    direction: [dir.x, dir.y, dir.z],
                    who: u32::from(heli_id),
                    ..noolith_data::game::combat::Hit::default()
                };
                if let Some(player) = self.game_actor() {
                    player.borrow_mut().take_hit(&hit);
                }
                self.pending_actor_hits.borrow_mut().push(hit);
            }
        }

        self.update_cam_effectors(dt);
        self.check_level_changers();
    }

    /// Returns and clears any pending level transition (`CSE_ALifeLevelChanger` or
    /// `jump_to_level`).
    pub fn take_level_change(&self) -> Option<LevelChange> {
        self.pending_level_change.borrow_mut().take()
    }

    /// Returns the currently prompted non-silent level transition, if any.
    pub fn prompted_level_change(&self) -> Option<LevelChange> {
        self.prompted_level_change.borrow().clone()
    }

    /// Accepts a prompted non-silent level transition.
    pub fn confirm_level_change(&self) {
        if let Some(change) = self.prompted_level_change.borrow_mut().take() {
            *self.pending_level_change.borrow_mut() = Some(change);
        }
    }

    /// Checks whether the actor has stepped into an online `CSE_ALifeLevelChanger`.
    pub fn check_level_changers(&self) {
        if self.pending_level_change.borrow().is_some() {
            return;
        }
        let Some(actor_obj) = self.find_object(0) else {
            return;
        };
        let Some(alife) = self.alife() else {
            return;
        };
        let actor_pos = actor_obj.borrow().desc.position;
        let current_level = lower(&self.level_name());
        let objects: Vec<(u16, ObjectRef)> = self
            .objects
            .borrow()
            .iter()
            .map(|(id, o)| (*id, o.clone()))
            .collect();

        let mut hit_changer: Option<(u16, bool, String, LevelChange)> = None;
        for (id, obj) in objects {
            if id == 0 {
                continue;
            }
            let Some(server) = alife.object(id) else {
                continue;
            };
            let is_changer = server
                .try_borrow()
                .is_ok_and(|s| s.kind.is(Kind::LevelChanger));
            if !is_changer {
                continue;
            }
            let (enabled, invitation) = match obj.try_borrow() {
                Ok(o) => (
                    o.world.level_changer_enabled,
                    o.world.level_changer_invitation.clone(),
                ),
                Err(_) => continue,
            };
            let Ok(s) = server.try_borrow() else {
                continue;
            };
            let mut shapes = RestrictorShapes::default();
            shapes.set_transform(
                &[s.position.x, s.position.y, s.position.z],
                &[s.angle.x, s.angle.y, s.angle.z],
            );
            for shape in &s.shapes {
                if shape.kind == noolith_data::game::server_entities::SpawnShapeType::Sphere {
                    shapes.add_sphere(
                        &[shape.sphere[0], shape.sphere[1], shape.sphere[2]],
                        shape.sphere[3],
                    );
                } else {
                    shapes.add_box(&shape.box_matrix);
                }
            }
            if !shapes.inside(&actor_pos, 0.5) {
                continue;
            }
            let mut dest_level = lower(&s.level_to_change);
            if dest_level.is_empty() {
                let mut graphs = self.graphs().borrow_mut();
                if let Some(game_graph) = graphs.game()
                    && game_graph.valid_vertex_id(u32::from(s.changer_next_graph_id))
                {
                    let lid = game_graph.vertices()[s.changer_next_graph_id as usize].level_id;
                    if let Some(lvl) = game_graph.levels().values().find(|l| l.id == lid) {
                        dest_level = lower(&lvl.name);
                    }
                }
            }
            if dest_level.is_empty() {
                continue;
            }
            let change = LevelChange {
                changer_id: id,
                dest_level,
                game_vertex_id: s.changer_next_graph_id,
                level_vertex_id: s.changer_next_node_id,
                position: [
                    s.changer_next_position.x,
                    s.changer_next_position.y,
                    s.changer_next_position.z,
                ],
                angles: [
                    s.changer_next_angles.x,
                    s.changer_next_angles.y,
                    s.changer_next_angles.z,
                ],
                silent: s.silent_mode,
                invitation: if invitation.is_empty() {
                    "level_changer_invitation".to_string()
                } else {
                    invitation
                },
            };
            drop(s);
            let _ = current_level;
            hit_changer = Some((id, enabled, change.invitation.clone(), change));
            break;
        }

        let Some((id, enabled, invitation, change)) = hit_changer else {
            self.inside_level_changer.set(0xFFFF);
            *self.prompted_level_change.borrow_mut() = None;
            return;
        };
        if self.inside_level_changer.get() == id {
            return;
        }
        self.inside_level_changer.set(id);
        if !enabled {
            if !change.silent && self.is_game_ui_active() {
                self.show_level_changer_dialog(&invitation, false);
            }
            return;
        }
        if change.silent {
            *self.pending_level_change.borrow_mut() = Some(change);
        } else {
            *self.prompted_level_change.borrow_mut() = Some(change);
            if self.is_game_ui_active() {
                self.show_level_changer_dialog(&invitation, true);
            }
        }
    }

    fn show_level_changer_dialog(&self, invitation: &str, enabled: bool) {
        let escaped = invitation.replace('\\', "\\\\").replace('\'', "\\'");
        let template = if enabled {
            "message_box_change_level"
        } else {
            "message_box_change_level_disabled"
        };
        let code = format!(
            "if CUIMessageBoxEx then \
                local mb = CUIMessageBoxEx() \
                mb:InitMessageBox('{template}') \
                mb:SetText(game.translate_string('{escaped}')) \
                if {enabled} then \
                    mb:AddCallback('msg_box', ui_events.MESSAGE_BOX_YES_CLICKED, __noolith_confirm_level_change) \
                    mb:AddCallback('msg_box', ui_events.MESSAGE_BOX_OK_CLICKED, __noolith_confirm_level_change) \
                end \
                __noolith_lchanger_mb = mb \
                mb:ShowDialog(true) \
            end"
        );
        let _ = self.run_string(&code);
    }

    /// Resolves a `LevelChange` target for `jump_to_level <dest_level>`.
    pub fn jump_to_level_target(&self, dest_level: &str) -> Option<LevelChange> {
        let wanted = lower(dest_level);
        if let Some(alife) = self.alife() {
            for id in alife.ids() {
                let Some(obj) = alife.object(id) else {
                    continue;
                };
                let o = obj.borrow();
                if !o.kind.is(Kind::LevelChanger) {
                    continue;
                }
                let mut target_lvl = lower(&o.level_to_change);
                if target_lvl.is_empty() {
                    let mut graphs = self.graphs().borrow_mut();
                    if let Some(gg) = graphs.game()
                        && gg.valid_vertex_id(u32::from(o.changer_next_graph_id))
                    {
                        let lid = gg.vertices()[o.changer_next_graph_id as usize].level_id;
                        if let Some(lvl) = gg.levels().values().find(|l| l.id == lid) {
                            target_lvl = lower(&lvl.name);
                        }
                    }
                }
                if target_lvl == wanted {
                    return Some(LevelChange {
                        changer_id: id,
                        dest_level: wanted,
                        game_vertex_id: o.changer_next_graph_id,
                        level_vertex_id: o.changer_next_node_id,
                        position: [
                            o.changer_next_position.x,
                            o.changer_next_position.y,
                            o.changer_next_position.z,
                        ],
                        angles: [
                            o.changer_next_angles.x,
                            o.changer_next_angles.y,
                            o.changer_next_angles.z,
                        ],
                        silent: true,
                        invitation: String::new(),
                    });
                }
            }
        }
        let mut graphs = self.graphs().borrow_mut();
        let gg = graphs.game()?;
        let lvl = gg.find_level(&wanted)?;
        let lid = lvl.id;
        let (gvid, v) = gg
            .vertices()
            .iter()
            .enumerate()
            .find(|(_, v)| v.level_id == lid)?;
        Some(LevelChange {
            changer_id: 0xFFFF,
            dest_level: wanted,
            game_vertex_id: gvid as u16,
            level_vertex_id: v.level_vertex_id,
            position: v.level_point,
            angles: [0.0; 3],
            silent: true,
            invitation: String::new(),
        })
    }

    /// Tears down the current level's online objects while preserving `Engine`
    /// and `ALife` for a transition to `change.dest_level`. Moves `se_actor` to
    /// the destination game vertex FIRST so `utils.level_changing()` returns
    /// `true` during binder `save` and `net_destroy`.
    pub fn begin_level_change(&self, change: &LevelChange) {
        self.sync_actor_inventory();
        let _ = self.run_string(
            "if db and db.storage and db.storage[0] then db.storage[0].disable_input_time = nil end __noolith_lchanger_mb = nil",
        );
        if let Some(actor) = self.alife().and_then(|alife| alife.actor()) {
            let mut a = actor.borrow_mut();
            a.position = Fvector::new(change.position[0], change.position[1], change.position[2]);
            a.angle = Fvector::new(change.angles[0], change.angles[1], change.angles[2]);
            a.torso = Fvector::new(change.angles[1], change.angles[0], 0.0);
            if change.game_vertex_id != 0xFFFF {
                a.game_vertex_id = change.game_vertex_id;
            }
            if change.level_vertex_id != 0xFFFF_FFFF {
                a.level_vertex_id = change.level_vertex_id;
            }
        }
        if let Some(player) = self.game_actor() {
            let mut p = player.borrow_mut();
            p.position = change.position;
            p.heading = change.angles[1];
            p.level = change.dest_level.clone();
        }
        let online_objects: Vec<ObjectRef> = self.objects.borrow().values().cloned().collect();
        for obj in &online_objects {
            self.save_binder_data(obj, false);
        }
        self.destroy_all_objects();
        let _ = self.run_string(
            "if rawget(_G, 'db') then \
                db.zone_by_name = {} \
                db.script_ids = {} \
                db.heli = {} \
                db.camp_storage = {} \
                db.heli_enemies = {} \
                db.heli_enemy_count = 0 \
                db.anim_obj_by_name = {} \
                db.signal_light = {} \
                db.anomaly_by_name = {} \
                db.level_doors = {} \
                db.no_weap_zones = {} \
                db.sl_by_name = {} \
                db.bridge_by_name = {} \
            end \
            if rawget(_G, 'smart_terrain_control') then \
                smart_terrain_control.current_smart_id = nil \
            end \
            if rawget(_G, 'sr_light') and sr_light.clean_up then \
                sr_light.clean_up() \
            end",
        );
        if let Some(alife) = self.alife() {
            alife.switch_all_offline_for_level_change(self);
        }
        self.alife_switches.borrow_mut().clear();
        self.pending_level_objects.borrow_mut().clear();
        *self.level_scheduler.borrow_mut() = noolith_data::scheduler::ObjectScheduler::new();
        self.clear_attached_items();
        if let Ok(mut post) = self.post_effectors.try_borrow_mut() {
            post.playing = noolith_data::game::post_process::PostProcessEffectors::default();
            post.night_vision = false;
        }
        if let Ok(mut cam) = self.cam_effectors.try_borrow_mut() {
            cam.playing.clear();
            cam.cam.clear();
            for (_, entry) in std::mem::take(&mut cam.complex) {
                if entry.sound_handle != 0 {
                    self.host().stop_sound(entry.sound_handle, false);
                }
            }
        }
        self.weapon_blocks.set(0);
        self.weapon_shown.set(true);
        self.hud_visible.set(true);
        self.inside_level_changer.set(0xFFFF);
        *self.pending_level_change.borrow_mut() = None;
        *self.prompted_level_change.borrow_mut() = None;
    }

    /// Switches `level.name()` to `change.dest_level` once the new level is ready.
    pub fn finish_level_change(&self, change: &LevelChange) {
        self.set_level_name(&change.dest_level);
        if let Some(alife) = self.alife() {
            alife.mark_switchables_dirty();
        }
    }

    /// Executes a complete level transition in-place (used by the script harness
    /// and tests) and spawns the actor's `game_object` on the destination level.
    pub fn change_level(&self, change: &LevelChange) -> Option<ObjectRef> {
        self.begin_level_change(change);
        self.finish_level_change(change);
        let heading = change.angles[1];
        let direction = [-heading.sin(), 0.0, heading.cos()];
        self.host().set_actor_position(change.position);
        self.host().set_actor_direction(heading);
        self.spawn_object(crate::game_object::ObjectSpawn {
            id: 0,
            name: "actor".to_string(),
            section: "actor".to_string(),
            position: change.position,
            direction,
            ..crate::game_object::ObjectSpawn::default()
        })
    }

    fn load_cam_motion(&self, file: &str) -> Option<Rc<ObjectMotion>> {
        let key = lower(&file.replace('\\', "/"));
        if let Some(known) = self.cam_effectors.borrow().files.get(&key).cloned() {
            return known;
        }
        let base = format!("{}/anims/{key}", self.data_dir());
        let bytes = self.host().read_file(&base).or_else(|| {
            (!key.ends_with(".anm"))
                .then(|| self.host().read_file(&format!("{base}.anm")))
                .flatten()
        });
        let motion = bytes.and_then(|bytes| {
            let mut motion = ObjectMotion::default();
            motion.load(&bytes).then(|| Rc::new(motion))
        });
        self.cam_effectors
            .borrow_mut()
            .files
            .insert(key, motion.clone());
        motion
    }

    pub fn add_cam_effector(
        &self,
        id: i32,
        file: &str,
        looped: bool,
        callback: &str,
        global_cam: bool,
        fov: f32,
    ) {
        let motion = self.load_cam_motion(file);
        let duration = motion.as_ref().map_or(1.5, |m| m.duration().max(0.05));
        let mut store = self.cam_effectors.borrow_mut();
        if let Some(motion) = motion {
            store.playing.add(id, motion, looped, global_cam, fov);
        } else {
            store.playing.remove(id);
        }
        store.cam.insert(
            id,
            CamEffector {
                file: file.to_string(),
                looped,
                remaining_s: duration,
                callback: callback.to_string(),
                global_cam,
                fov,
            },
        );
    }

    pub fn remove_cam_effector(&self, id: i32) {
        let mut store = self.cam_effectors.borrow_mut();
        store.playing.remove(id);
        store.cam.remove(&id);
    }

    /// Returns whether any `.anm` camera spline is currently active.
    pub fn has_cam_effectors(&self) -> bool {
        self.cam_effectors
            .try_borrow()
            .is_ok_and(|store| !store.playing.is_empty())
    }

    /// Evaluates all active `.anm` camera effectors onto `base` in X-Ray space.
    pub fn apply_cam_effectors(&self, base: CameraPose) -> CameraPose {
        self.cam_effectors
            .try_borrow()
            .map_or(base, |store| store.playing.apply(base))
    }

    pub fn add_complex_effector(&self, section: &str, id: i32, factor: f32) {
        self.remove_complex_effector(id);
        let (pp_file, pp_cyclic, cam_file, cam_cyclic, snd_names) = {
            let sys = self.system_ini();
            let sys = sys.borrow();
            if !sys.section_exist(section) {
                return;
            }
            let pp_file = sys.read_string(section, "pp_eff_name").map(str::to_string);
            let pp_cyclic = sys
                .read_string(section, "pp_eff_cyclic")
                .is_some_and(Ini::is_bool);
            let cam_file = sys.read_string(section, "cam_eff_name").map(str::to_string);
            let cam_cyclic = sys
                .read_string(section, "cam_eff_cyclic")
                .is_some_and(Ini::is_bool);
            let snd = sys.read_string(section, "snd").map(str::to_string);
            (pp_file, pp_cyclic, cam_file, cam_cyclic, snd)
        };
        let mut entry = ComplexEffector {
            pp_id: None,
            cam_id: None,
            sound_handle: 0,
        };
        if let Some(file) = pp_file.filter(|f| !f.is_empty()) {
            self.add_post_effector(id, &file, pp_cyclic);
            self.host().post_process_effector(id, &file, pp_cyclic);
            if let Ok(mut effectors) = self.post_effectors.try_borrow_mut() {
                effectors
                    .playing
                    .set_current_factor(id, factor.clamp(0.0, 1.0));
            }
            entry.pp_id = Some(id);
        }
        if let Some(file) = cam_file.filter(|f| !f.is_empty()) {
            self.add_cam_effector(id, &file, cam_cyclic, "", false, 0.0);
            entry.cam_id = Some(id);
        }
        if let Some(snd) = snd_names.filter(|s| !s.is_empty()) {
            let first = snd.split(',').next().unwrap_or("").trim();
            if !first.is_empty() {
                entry.sound_handle = self.host().start_sound(&SoundPlay {
                    name: first.to_string(),
                    volume: factor.clamp(0.0, 1.0),
                    ..SoundPlay::default()
                });
            }
        }
        self.cam_effectors.borrow_mut().complex.insert(id, entry);
    }

    pub fn remove_complex_effector(&self, id: i32) {
        let removed = self.cam_effectors.borrow_mut().complex.remove(&id);
        if let Some(entry) = removed {
            if let Some(pp_id) = entry.pp_id {
                let stopped = self
                    .post_effectors
                    .try_borrow_mut()
                    .is_ok_and(|mut e| e.playing.stop(pp_id, 1.0));
                if stopped {
                    self.host().post_process_effector(pp_id, "", false);
                }
            }
            if let Some(cam_id) = entry.cam_id {
                self.remove_cam_effector(cam_id);
            }
            if entry.sound_handle != 0 {
                self.host().stop_sound(entry.sound_handle, true);
            }
        }
    }

    pub(crate) fn update_cam_effectors(&self, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let mut callbacks = Vec::new();
        {
            let Ok(mut store) = self.cam_effectors.try_borrow_mut() else {
                return;
            };
            store.playing.step(dt);
            let mut finished = Vec::new();
            for (&id, eff) in &mut store.cam {
                if !eff.looped {
                    eff.remaining_s -= dt;
                    if eff.remaining_s <= 0.0 {
                        finished.push(id);
                        if !eff.callback.is_empty() {
                            callbacks.push(eff.callback.clone());
                        }
                    }
                }
            }
            for id in finished {
                store.cam.remove(&id);
            }
        }
        for cb in callbacks {
            if let Err(error) = self.call_function(&cb) {
                self.log(
                    LogLevel::Error,
                    &format!("cam_effector callback {cb}: {error}"),
                );
            }
        }
    }
}

// ---- `game_object` methods ----

fn set_fastcall(stack: &mut Stack) -> Result<i32, String> {
    let (core, object) = this_core(stack)?;
    let l = stack.l;
    // SAFETY: `l` is the live Lua state of this call.
    let next = unsafe {
        if !lua_isfunction(l, 2) {
            None
        } else {
            lua_pushvalue(l, 2);
            let fn_ref = luaL_ref(l, LUA_REGISTRYINDEX);
            let obj_ref = if stack.top() >= 3 && !lua_isnil(l, 3) {
                lua_pushvalue(l, 3);
                luaL_ref(l, LUA_REGISTRYINDEX)
            } else {
                LUA_NOREF
            };
            Some((fn_ref, obj_ref))
        }
    };
    let prev = object
        .try_borrow_mut()
        .map_err(q)?
        .world
        .fastcall
        .replace_or(next);
    if let Some((fn_ref, obj_ref)) = prev {
        let l = core.state();
        // SAFETY: releasing previous registry references owned by `object`.
        unsafe {
            luaL_unref(l, LUA_REGISTRYINDEX, fn_ref);
            if obj_ref != LUA_NOREF {
                luaL_unref(l, LUA_REGISTRYINDEX, obj_ref);
            }
        }
    }
    Ok(0)
}

trait OptionReplaceExt<T> {
    fn replace_or(&mut self, next: Option<T>) -> Option<T>;
}

impl<T> OptionReplaceExt<T> for Option<T> {
    fn replace_or(&mut self, next: Option<T>) -> Option<T> {
        std::mem::replace(self, next)
    }
}

fn apply_hit(stack: &mut Stack) -> Result<i32, String> {
    let (core, victim) = this_core(stack)?;
    let h = stack.get::<ScriptHit>(2).map_err(q)?;
    let who_id = h
        .draftsman
        .as_ref()
        .and_then(|d| d.try_borrow().ok().map(|o| o.desc.id))
        .unwrap_or(0xFFFF);
    let (victim_id, invulnerable) = {
        let v = victim.try_borrow().map_err(q)?;
        (v.desc.id, v.invulnerable)
    };
    let heli_hit_cb = core.script_callback_id("helicopter_on_hit");
    let is_heli = core
        .alife()
        .and_then(|a| a.object(victim_id))
        .and_then(|s| s.try_borrow().ok().map(|s| s.kind.is(Kind::Helicopter)))
        .unwrap_or(false)
        || (heli_hit_cb >= 0
            && victim
                .try_borrow()
                .is_ok_and(|o| o.has_callback(heli_hit_cb)));
    if is_heli {
        if !invulnerable
            && h.power > 0.0
            && let Ok(mut v) = victim.try_borrow_mut()
            && !v.world.heli.immortal
        {
            v.world.heli.health = (v.world.heli.health - h.power).clamp(0.0, 1.0);
        }
        if heli_hit_cb >= 0
            && victim
                .try_borrow()
                .is_ok_and(|o| o.has_callback(heli_hit_cb))
        {
            core.object_callback(
                &victim,
                heli_hit_cb,
                &[
                    Arg::Number(f64::from(h.power)),
                    Arg::Number(f64::from(h.impulse)),
                    Arg::Number(f64::from(h.hit_type)),
                    Arg::Number(f64::from(who_id)),
                ],
            );
        }
        return Ok(0);
    }
    core.notify_creature_hit(
        victim_id,
        h.power,
        [h.direction.x, h.direction.y, h.direction.z],
        who_id,
    );
    if invulnerable || h.power <= 0.0 {
        return Ok(0);
    }
    if victim_id == 0 {
        if let Some(player) = core.game_actor() {
            let mut p = player.borrow_mut();
            p.condition.health = (p.condition.health - h.power).clamp(0.0, 1.0);
        }
        return Ok(0);
    }
    if let Some(alife) = core.alife()
        && let Some(server) = alife.object(victim_id)
    {
        let (is_creature, next_health) = {
            let s = server.borrow();
            (s.kind.is(Kind::Creature), s.health - h.power)
        };
        if is_creature {
            if next_health <= 0.0 {
                if let Ok(mut v) = victim.try_borrow_mut() {
                    v.world.death_time_ms = core.host().time_global();
                }
                core.alife_died(victim_id, who_id);
            } else {
                alife.set_health(victim_id, next_health);
            }
        }
    }
    Ok(0)
}

fn kill_object(stack: &mut Stack) -> Result<i32, String> {
    let (core, victim) = this_core(stack)?;
    let victim_id = victim.try_borrow().map_err(q)?.desc.id;
    let killer_id = object_arg(stack, 2)
        .and_then(|d| d.try_borrow().ok().map(|o| o.desc.id))
        .unwrap_or(victim_id);
    if let Ok(mut v) = victim.try_borrow_mut() {
        v.world.death_time_ms = core.host().time_global();
    }
    if victim_id == 0
        && let Some(player) = core.game_actor()
    {
        player.borrow_mut().condition.health = 0.0;
    }
    core.alife_died(victim_id, killer_id);
    Ok(0)
}

fn bone_position(stack: &mut Stack) -> Result<i32, String> {
    let object = this(stack)?;
    let bone = stack.string_lenient(2);
    let mut pos = object.try_borrow().map_err(q)?.position();
    let lower = bone.to_ascii_lowercase();
    if lower.contains("head") || lower.contains("eye") {
        pos.y += 1.6;
    } else if lower.contains("spine") || lower.contains("pelvis") || lower.contains("torso") {
        pos.y += 1.0;
    }
    stack.push_object(pos)?;
    Ok(1)
}

fn best_cover(stack: &mut Stack) -> Result<i32, String> {
    let (core, _) = this_core(stack)?;
    let self_pos = stack.get::<Fvector>(2).map_err(q)?;
    let enemy_pos = stack.get::<Fvector>(3).unwrap_or(self_pos);
    let radius = stack.number_lenient(4).max(1.0) as f32;
    let min_dist = stack.number_lenient(5).max(0.0) as f32;
    let level_name = core.level_name();
    if level_name.is_empty() {
        return nil(stack);
    }
    let found = core
        .graphs()
        .borrow_mut()
        .level(&level_name)
        .and_then(|graph| {
            let mut dir = self_pos - enemy_pos;
            if dir.square_magnitude() < 1e-4 {
                dir = Fvector::new(0.0, 0.0, 1.0);
            } else {
                dir = dir.normalize();
            }
            let dist = radius.min(min_dist.max(4.0));
            let target = self_pos.mad(dir, dist * 0.5);
            let vid = graph.vertex_near(&[target.x, target.y, target.z]);
            graph.valid_vertex_id(vid).then(|| {
                let p = graph.position(vid);
                CoverPoint {
                    position: Fvector::new(p[0], p[1], p[2]),
                    level_vertex_id: vid,
                    smart_cover: false,
                }
            })
        });
    match found {
        Some(cover) => {
            stack.push_object(cover)?;
            Ok(1)
        }
        None => nil(stack),
    }
}

pub(crate) fn add_world(class: ClassBuilder<'_, ObjectHandle>) -> ClassBuilder<'_, ObjectHandle> {
    class
        .function(
            "fov",
            f!(|s| {
                let (core, _) = this_core(s)?;
                number(s, f64::from(core.host().frame().fov))
            }),
        )
        .function(
            "set_actor_position",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let pos = s.get::<Fvector>(2).map_err(q)?;
                let p = [pos.x, pos.y, pos.z];
                object.try_borrow_mut().map_err(q)?.desc.position = p;
                if let Some(actor) = core.alife().and_then(|alife| alife.actor()) {
                    actor.borrow_mut().position = pos;
                }
                if let Some(player) = core.game_actor() {
                    player.borrow_mut().position = p;
                }
                core.host().set_actor_position(p);
                Ok(0)
            }),
        )
        .function(
            "set_actor_direction",
            f!(|s| {
                let (core, object) = this_core(s)?;
                // CoP passes `-patrol(way):point(0):sub(actor_pos):getH()` (heading in radians).
                let dir_arg = s.number_lenient(2) as f32;
                let heading = -dir_arg;
                let dir = [-heading.sin(), 0.0, heading.cos()];
                object.try_borrow_mut().map_err(q)?.desc.direction = dir;
                if let Some(actor) = core.alife().and_then(|alife| alife.actor()) {
                    let mut a = actor.borrow_mut();
                    a.torso.x = heading;
                    a.angle.y = heading;
                }
                if let Some(player) = core.game_actor() {
                    player.borrow_mut().heading = heading;
                }
                core.host().set_actor_direction(heading);
                Ok(0)
            }),
        )
        .function(
            "night_vision_enabled",
            f!(|s| {
                let (core, _) = this_core(s)?;
                let on = core.post_effectors.borrow().night_vision;
                boolean(s, on)
            }),
        )
        .function(
            "enable_night_vision",
            f!(|s| {
                let (core, _) = this_core(s)?;
                let want = s.boolean(2);
                if core.post_effectors.borrow().night_vision != want {
                    core.switch_night_vision();
                }
                Ok(0)
            }),
        )
        .function(
            "torch_enabled",
            f!(|s| {
                let (core, _) = this_core(s)?;
                boolean(s, core.host().torch_enabled())
            }),
        )
        .function(
            "enable_torch",
            f!(|s| {
                let (core, _) = this_core(s)?;
                core.host().set_torch_enabled(s.boolean(2));
                Ok(0)
            }),
        )
        .function(
            "disable_hit_marks",
            f!(|s| {
                if s.top() >= 2 {
                    let v = s.boolean(2);
                    write(s, |o| o.world.hit_marks_disabled = v)
                } else {
                    boolean(s, read(s, |o| o.world.hit_marks_disabled)?)
                }
            }),
        )
        .function(
            "enable_anomaly",
            f!(|s| write(s, |o| o.world.anomaly_enabled = true)),
        )
        .function(
            "disable_anomaly",
            f!(|s| write(s, |o| o.world.anomaly_enabled = false)),
        )
        .function(
            "anomaly_enabled",
            f!(|s| boolean(s, read(s, |o| o.world.anomaly_enabled)?)),
        )
        .function(
            "get_anomaly_power",
            f!(|s| number(s, f64::from(read(s, |o| o.world.anomaly_power)?))),
        )
        .function(
            "set_anomaly_power",
            f!(|s| {
                let p = s.number_lenient(2) as f32;
                write(s, |o| o.world.anomaly_power = p)
            }),
        )
        .function(
            "enable_level_changer",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.level_changer_enabled = v)
            }),
        )
        .function(
            "is_level_changer_enabled",
            f!(|s| boolean(s, read(s, |o| o.world.level_changer_enabled)?)),
        )
        .function(
            "set_level_changer_invitation",
            f!(|s| {
                let inv = s.string_lenient(2);
                write(s, |o| o.world.level_changer_invitation = inv)
            }),
        )
        .function(
            "set_nonscript_usable",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.nonscript_usable = v)
            }),
        )
        .function(
            "play_cycle",
            f!(|s| {
                let anim = s.string_lenient(2);
                write(s, |o| o.world.cycle_anim = anim)
            }),
        )
        .function("set_fastcall", f!(set_fastcall))
        .function(
            "set_const_force",
            f!(|s| {
                let dir = s.get::<Fvector>(2).unwrap_or_default();
                let force = s.number_lenient(3) as f32;
                let time_ms = int(s, 4);
                write(s, |o| o.world.const_force = Some((dir, force, time_ms)))
            }),
        )
        .function(
            "start_particles",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let name = s.string_lenient(2);
                let bone = s.string_lenient(3);
                let (pos, prev) = {
                    let mut o = object.try_borrow_mut().map_err(q)?;
                    let pos = o.desc.position;
                    let handle = core.host().start_particles(&name, pos);
                    let prev = o.world.particles.insert(bone, handle);
                    (pos, prev)
                };
                let _ = pos;
                if let Some(old) = prev.filter(|&h| h != 0) {
                    core.host().stop_particles(old, true);
                    core.host().remove_particles(old);
                }
                Ok(0)
            }),
        )
        .function(
            "stop_particles",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let bone = s.string_lenient(3);
                let old = object
                    .try_borrow_mut()
                    .map_err(q)?
                    .world
                    .particles
                    .remove(&bone);
                if let Some(handle) = old.filter(|&h| h != 0) {
                    core.host().stop_particles(handle, true);
                    core.host().remove_particles(handle);
                }
                Ok(0)
            }),
        )
        .function(
            "get_campfire",
            f!(|s| {
                let object = this(s)?;
                s.push_object(CampfireHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_artefact",
            f!(|s| {
                let object = this(s)?;
                s.push_object(ArtefactHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_hanging_lamp",
            f!(|s| {
                let object = this(s)?;
                s.push_object(HangingLampHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_physics_shell",
            f!(|s| {
                let object = this(s)?;
                s.push_object(PhysicsShellHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_physics_object",
            f!(|s| {
                let object = this(s)?;
                s.push_object(PhysicObjectHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_helicopter",
            f!(|s| {
                let object = this(s)?;
                s.push_object(HelicopterHandle(object))?;
                Ok(1)
            }),
        )
        .function(
            "get_car",
            f!(|s| {
                let object = this(s)?;
                s.push_object(CarHandle(object))?;
                Ok(1)
            }),
        )
        // Doors (`ph_door`, `bind_door_labx8`).
        .function(
            "on_door_is_closed",
            f!(|s| write(s, |o| o.world.door_open = false)),
        )
        .function(
            "on_door_is_open",
            f!(|s| write(s, |o| o.world.door_open = true)),
        )
        .function(
            "register_door_for_npc",
            f!(|s| write(s, |o| o.world.door_registered_for_npc = true)),
        )
        .function(
            "unregister_door_for_npc",
            f!(|s| write(s, |o| o.world.door_registered_for_npc = false)),
        )
        .function(
            "lock_door_for_npc",
            f!(|s| write(s, |o| o.world.door_locked_for_npc = true)),
        )
        .function(
            "unlock_door_for_npc",
            f!(|s| write(s, |o| o.world.door_locked_for_npc = false)),
        )
        .function(
            "is_door_locked_for_npc",
            f!(|s| boolean(s, read(s, |o| o.world.door_locked_for_npc)?)),
        )
        .function("is_door_blocked_by_npc", |s| boolean(s, false))
        // Combat, damage, death & bones.
        .function("hit", f!(apply_hit))
        .function("kill", f!(kill_object))
        .function(
            "explode",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let id = object.try_borrow().map_err(q)?.desc.id;
                object.try_borrow_mut().map_err(q)?.dead = true;
                if let Some(alife) = core.alife()
                    && let Some(server) = alife.object(id)
                {
                    alife.release(core, &server);
                }
                Ok(0)
            }),
        )
        .function(
            "death_time",
            f!(|s| number(s, f64::from(read(s, |o| o.world.death_time_ms)?))),
        )
        .function("bone_position", f!(bone_position))
        .function("get_bone_id", |s| number(s, 0.0))
        .function(
            "location_on_path",
            f!(|s| {
                let pos = read(s, GameObject::position)?;
                let _ = s.put(3, pos);
                Ok(0)
            }),
        )
        .function("best_cover", f!(best_cover))
        .function("find_best_cover", f!(best_cover))
        .function(
            "set_visual_name",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let name = s.string_lenient(2);
                let id = object.try_borrow().map_err(q)?.desc.id;
                if let Some(server) = core.alife().and_then(|alife| alife.object(id)) {
                    server.borrow_mut().visual_name = name;
                }
                Ok(0)
            }),
        )
        .function(
            "profile_name",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let id = object.try_borrow().map_err(q)?.desc.id;
                let profile = core
                    .alife()
                    .and_then(|alife| alife.object(id))
                    .map_or_else(String::new, |srv| {
                        srv.borrow().trader.character_profile.clone()
                    });
                text(s, &profile)
            }),
        )
        .function(
            "force_set_goodwill",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let goodwill = int(s, 2);
                let to = match object_arg(s, 3) {
                    Some(who) => who.try_borrow().map_err(q)?.desc.id,
                    None => int(s, 3) as u16,
                };
                if let Some(alife) = core.alife() {
                    let id = object.try_borrow().map_err(q)?.desc.id;
                    let community = alife.community_of(id);
                    let relation = alife.with_communities(core, |table| {
                        table.relation(community, alife.community_of(to))
                    });
                    alife.set_goodwill(
                        core,
                        id,
                        to,
                        goodwill
                            .wrapping_sub(alife.community_goodwill(community, to))
                            .wrapping_sub(relation),
                    );
                }
                Ok(0)
            }),
        )
        .function(
            "set_trader_global_anim",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let now = core.host().time_global();
                object
                    .try_borrow_mut()
                    .map_err(q)?
                    .world
                    .trader_global_anim_ms = now.wrapping_add(2000).max(1);
                Ok(0)
            }),
        )
        .function(
            "set_trader_head_anim",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let now = core.host().time_global();
                object
                    .try_borrow_mut()
                    .map_err(q)?
                    .world
                    .trader_head_anim_ms = now.wrapping_add(1500).max(1);
                Ok(0)
            }),
        )
        .function(
            "set_trader_sound",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let snd = s.string_lenient(2);
                let now = core.host().time_global();
                let pos = object.try_borrow().map_err(q)?.desc.position;
                if !snd.is_empty() {
                    let _ = core.host().start_sound(&SoundPlay {
                        name: snd,
                        positioned: true,
                        position: pos,
                        ..SoundPlay::default()
                    });
                }
                let mut o = object.try_borrow_mut().map_err(q)?;
                o.world.trader_sound_ms = now.wrapping_add(2000).max(1);
                o.world.trader_head_anim_ms = now.wrapping_add(1500).max(1);
                Ok(0)
            }),
        )
        .function(
            "external_sound_start",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let snd = s.string_lenient(2);
                let pos = object.try_borrow().map_err(q)?.desc.position;
                let handle = if snd.is_empty() {
                    0
                } else {
                    core.host().start_sound(&SoundPlay {
                        name: snd,
                        positioned: true,
                        position: pos,
                        ..SoundPlay::default()
                    })
                };
                let old = std::mem::replace(
                    &mut object.try_borrow_mut().map_err(q)?.world.trader_ext_sound,
                    handle,
                );
                if old != 0 {
                    core.host().stop_sound(old, true);
                }
                Ok(0)
            }),
        )
        .function(
            "external_sound_stop",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let old =
                    std::mem::take(&mut object.try_borrow_mut().map_err(q)?.world.trader_ext_sound);
                if old != 0 {
                    core.host().stop_sound(old, true);
                }
                Ok(0)
            }),
        )
        // Scripted monster / entity control (`mob_walker`, `mob_home`, `mob_jump`, etc.).
        .function(
            "script",
            f!(|s| {
                let on = s.boolean(2);
                let name = if on {
                    s.string_lenient(3)
                } else {
                    String::new()
                };
                write(s, |o| {
                    o.world.script_controlled = on;
                    o.world.script_name = name;
                    if !on {
                        o.world.monster_actions.clear();
                    }
                })
            }),
        )
        .function(
            "get_script",
            f!(|s| boolean(s, read(s, |o| o.world.script_controlled)?)),
        )
        .function(
            "get_script_name",
            f!(|s| text(s, &read(s, |o| o.world.script_name.clone())?)),
        )
        .function(
            "command",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let mut act = s.get::<EntityAction>(2).unwrap_or_default();
                act.started_ms = core.host().time_global();
                let reset = s.boolean(3);
                let mut o = object.try_borrow_mut().map_err(q)?;
                if reset {
                    o.world.monster_actions.clear();
                }
                o.world.monster_actions.push(act);
                Ok(0)
            }),
        )
        .function(
            "action",
            f!(|s| {
                let act = read(s, |o| o.world.monster_actions.first().cloned())?;
                match act {
                    Some(act) => {
                        s.push_object(act)?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function(
            "get_current_action",
            f!(|s| {
                let act = read(s, |o| o.world.monster_actions.first().cloned())?;
                match act {
                    Some(act) => {
                        s.push_object(act)?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function(
            "reset_action",
            f!(|s| write(s, |o| o.world.monster_actions.clear())),
        )
        .function(
            "reset_action_queue",
            f!(|s| write(s, |o| o.world.monster_actions.clear())),
        )
        .function(
            "action_count",
            f!(|s| number(s, read(s, |o| o.world.monster_actions.len())? as f64)),
        )
        .function(
            "action_by_index",
            f!(|s| {
                let idx = int(s, 2).max(0) as usize;
                let act = read(s, |o| o.world.monster_actions.get(idx).cloned())?;
                match act {
                    Some(act) => {
                        s.push_object(act)?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function("can_script_capture", |s| boolean(s, true))
        .function("fake_death_fall_down", |s| boolean(s, true))
        .function("fake_death_stand_up", |s| boolean(s, true))
        .function("skip_transfer_enemy", nothing)
        .function("get_fsm_state", |s| number(s, 0.0))
        .function(
            "jump",
            f!(|s| {
                let (core, object) = this_core(s)?;
                if let Ok(target) = s.get::<Fvector>(2) {
                    let mut o = object.try_borrow_mut().map_err(q)?;
                    let cur = o.position();
                    let next = cur.mad((target - cur).normalize_safe(), 2.0);
                    o.desc.position = [next.x, next.y, next.z];
                    let id = o.desc.id;
                    drop(o);
                    if let Some(srv) = core.alife().and_then(|a| a.object(id))
                        && let Ok(mut so) = srv.try_borrow_mut()
                    {
                        so.position = next;
                    }
                }
                Ok(0)
            }),
        )
        .function(
            "set_home",
            f!(|s| {
                let path = match s.value(2) {
                    Value::Str(p) => p,
                    Value::Number(v) => format!("vertex_{}", v as u32),
                    _ => String::new(),
                };
                let min_r = s.number_lenient(3) as f32;
                let max_r = s.number_lenient(4) as f32;
                let aggressive = s.boolean(5);
                let mid_r = if s.top() >= 6 {
                    s.number_lenient(6) as f32
                } else {
                    (min_r + max_r) * 0.5
                };
                write(s, |o| {
                    o.world.home = Some(MonsterHome {
                        path,
                        min_radius: min_r,
                        max_radius: max_r,
                        aggressive,
                        middle_radius: mid_r,
                    });
                })
            }),
        )
        .function("remove_home", f!(|s| write(s, |o| o.world.home = None)))
        .function(
            "at_home",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let (pos, home) = {
                    let o = object.try_borrow().map_err(q)?;
                    (o.position(), o.world.home.clone())
                };
                let inside = match home {
                    None => true,
                    Some(home) => {
                        let center = if let Some(vid) = home
                            .path
                            .strip_prefix("vertex_")
                            .and_then(|v| v.parse::<u32>().ok())
                        {
                            core.with_level_graph(|g| {
                                g.filter(|g| g.valid_vertex_id(vid)).map(|g| {
                                    let p = g.position(vid);
                                    Fvector::new(p[0], p[1], p[2])
                                })
                            })
                        } else {
                            core.spawn().and_then(|sp| {
                                sp.patrols()
                                    .get(&home.path)
                                    .and_then(|p| p.points.first())
                                    .map(|pt| {
                                        Fvector::new(pt.position[0], pt.position[1], pt.position[2])
                                    })
                            })
                        };
                        center.is_none_or(|c| pos.distance_to(c) <= home.max_radius.max(1.0))
                    }
                };
                boolean(s, inside)
            }),
        )
        .function(
            "get_enemy",
            f!(|s| {
                let (core, object) = this_core(s)?;
                match core.best_enemy_of(&object) {
                    Some(enemy) => {
                        s.push_object(ObjectHandle(enemy))?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function(
            "get_corpse",
            f!(|s| {
                this(s)?;
                nil(s)
            }),
        )
        .function(
            "set_manual_invisibility",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.manual_invisibility = v)
            }),
        )
        .function(
            "set_invisible",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.invisible = v)
            }),
        )
        .function(
            "force_visibility_state",
            f!(|s| {
                let v = int(s, 2);
                write(s, |o| {
                    o.world.visibility_state = v;
                    o.world.invisible = v == 0;
                })
            }),
        )
        .function(
            "force_stand_sleep_animation",
            f!(|s| write(s, |o| o.world.stand_sleep = true)),
        )
        .function(
            "release_stand_sleep_animation",
            f!(|s| write(s, |o| o.world.stand_sleep = false)),
        )
        .function(
            "set_override_animation",
            f!(|s| {
                let anim = s.string_lenient(2);
                write(s, |o| o.world.override_animation = anim)
            }),
        )
        .function(
            "clear_override_animation",
            f!(|s| write(s, |o| o.world.override_animation.clear())),
        )
        .function(
            "set_alien_control",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.alien_control = v)
            }),
        )
        .function(
            "set_custom_panic_threshold",
            f!(|s| {
                let v = s.number_lenient(2) as f32;
                write(s, |o| o.world.panic_threshold = v)
            }),
        )
        .function(
            "set_default_panic_threshold",
            f!(|s| write(s, |o| o.world.panic_threshold = 0.0)),
        )
        .function(
            "poltergeist_set_actor_ignore",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.actor_ignore = v)
            }),
        )
        .function(
            "burer_set_force_gravi_attack",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.force_gravi_attack = v)
            }),
        )
        .function(
            "set_force_anti_aim",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.force_anti_aim = v)
            }),
        )
        .function(
            "sniper_fire_mode",
            f!(|s| {
                if s.top() >= 2 {
                    let v = s.boolean(2);
                    write(s, |o| o.world.sniper_fire_mode = v)
                } else {
                    boolean(s, read(s, |o| o.world.sniper_fire_mode)?)
                }
            }),
        )
        .function(
            "set_visual_memory_enabled",
            f!(|s| {
                let v = s.boolean(2);
                write(s, |o| o.world.visual_memory_enabled = v)
            }),
        )
        .function(
            "enable_memory_object",
            f!(|s| {
                let object = this(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return Ok(0);
                };
                let target_id = target.try_borrow().map_err(q)?.desc.id;
                let enable = s.boolean(3);
                let mut o = object.try_borrow_mut().map_err(q)?;
                if enable {
                    o.person.disabled_memories.remove(&target_id);
                } else {
                    o.person.disabled_memories.insert(target_id);
                }
                Ok(0)
            }),
        )
        .function(
            "make_object_visible_somewhen",
            f!(|s| {
                let (core, object) = this_core(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return Ok(0);
                };
                let target_id = target.try_borrow().map_err(q)?.desc.id;
                let now = core.host().time_global();
                object
                    .try_borrow_mut()
                    .map_err(q)?
                    .person
                    .forced_visible
                    .insert(target_id, now);
                Ok(0)
            }),
        )
}

// ---- Class registrations ----

fn heli_of(stack: &Stack) -> Result<ObjectRef, String> {
    stack.with(1, |h: &HelicopterHandle| h.0.clone()).map_err(q)
}

macro_rules! heli_float_prop {
    ($field:ident) => {
        (
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.$field;
                number(s, f64::from(v))
            }),
            Some(f!(|s| {
                let o = heli_of(s)?;
                let v = s.number_lenient(2) as f32;
                o.try_borrow_mut().map_err(q)?.world.heli.$field = v;
                Ok(0)
            })),
        )
    };
}

macro_rules! heli_bool_prop {
    ($field:ident) => {
        (
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.$field;
                boolean(s, v)
            }),
            Some(f!(|s| {
                let o = heli_of(s)?;
                let v = s.boolean(2);
                o.try_borrow_mut().map_err(q)?.world.heli.$field = v;
                Ok(0)
            })),
        )
    };
}

pub fn register_world(lua: &mut Lua) -> Result<(), String> {
    lua.register("__noolith_confirm_level_change", |s| {
        if let Some(core) = s.core() {
            core.confirm_level_change();
        }
        Ok(0)
    });
    // `ChangeLevel(position, level_vertex_id, game_vertex_id, direction)`: OpenXRay's
    // script-driven silent level transition (`xrGame/level_script.cpp`).
    lua.register("ChangeLevel", |s| {
        let Some(core) = s.core() else {
            return Ok(0);
        };
        let Ok(pos) = s.get::<Fvector>(1) else {
            return Ok(0);
        };
        let level_vertex_id = f64_to_u32(s.number_lenient(2));
        let game_vertex_id = f64_to_u32(s.number_lenient(3)) as u16;
        let dir = s.get::<Fvector>(4).unwrap_or_default();
        let heading = (-dir.x).atan2(dir.z);
        let pitch = dir.y.clamp(-1.0, 1.0).asin();
        let dest_level = {
            let mut graphs = core.graphs().borrow_mut();
            graphs.game().and_then(|gg| {
                if !gg.valid_vertex_id(u32::from(game_vertex_id)) {
                    return None;
                }
                let lid = gg.vertices()[game_vertex_id as usize].level_id;
                gg.levels()
                    .values()
                    .find(|l| l.id == lid)
                    .map(|l| lower(&l.name))
            })
        };
        if let Some(dest_level) = dest_level.filter(|n| !n.is_empty()) {
            *core.pending_level_change.borrow_mut() = Some(LevelChange {
                changer_id: 0xFFFF,
                dest_level,
                game_vertex_id,
                level_vertex_id,
                position: [pos.x, pos.y, pos.z],
                angles: [pitch, heading, 0.0],
                silent: true,
                invitation: String::new(),
            });
        }
        Ok(0)
    });

    lua.class::<CoverPoint>("cover_point")
        .function(
            "position",
            f!(|s| {
                let p = s.get::<CoverPoint>(1).map_err(q)?.position;
                s.push_object(p)?;
                Ok(1)
            }),
        )
        .function(
            "level_vertex_id",
            f!(|s| {
                let v = s.get::<CoverPoint>(1).map_err(q)?.level_vertex_id;
                number(s, f64::from(v))
            }),
        )
        .function(
            "is_smart_cover",
            f!(|s| {
                let v = s.get::<CoverPoint>(1).map_err(q)?.smart_cover;
                boolean(s, v)
            }),
        )
        .register()?;

    lua.class::<CampfireHandle>("CZoneCampfire")
        .function(
            "is_on",
            f!(|s| {
                let o = s.with(1, |h: &CampfireHandle| h.0.clone()).map_err(q)?;
                let v = o.try_borrow().map_err(q)?.world.campfire_on;
                boolean(s, v)
            }),
        )
        .function(
            "turn_on",
            f!(|s| {
                let o = s.with(1, |h: &CampfireHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.campfire_on = true;
                Ok(0)
            }),
        )
        .function(
            "turn_off",
            f!(|s| {
                let o = s.with(1, |h: &CampfireHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.campfire_on = false;
                Ok(0)
            }),
        )
        .register()?;

    let artefact_cls = lua
        .class::<ArtefactHandle>("CArtefact")
        .function(
            "FollowByPath",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                let path = s.string_lenient(2);
                let idx = f64_to_u32(s.number_lenient(3));
                let force = s.get::<Fvector>(4).unwrap_or_default();
                o.try_borrow_mut().map_err(q)?.world.artefact_path = Some((path, idx, force));
                Ok(0)
            }),
        )
        .function(
            "SwitchVisibility",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.artefact_visible = s.boolean(2);
                Ok(0)
            }),
        )
        .function(
            "GetAfRank",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                let section = o.try_borrow().map_err(q)?.desc.section.clone();
                let rank = s
                    .core()
                    .and_then(|core| {
                        core.system_ini()
                            .borrow()
                            .read_string(&section, "af_rank")
                            .map(crate::server_objects::atoi)
                    })
                    .unwrap_or(0);
                number(s, f64::from(rank))
            }),
        );
    crate::exports_anomaly::add_artefact_methods(artefact_cls).register()?;

    lua.class::<HangingLampHandle>("hanging_lamp")
        .function(
            "turn_on",
            f!(|s| {
                let o = s.with(1, |h: &HangingLampHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.lamp_on = true;
                Ok(0)
            }),
        )
        .function(
            "turn_off",
            f!(|s| {
                let o = s.with(1, |h: &HangingLampHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.lamp_on = false;
                Ok(0)
            }),
        )
        .register()?;

    lua.class::<PhysicsElementHandle>("physics_element")
        .function("apply_force", nothing)
        .function(
            "is_fixed",
            f!(|s| {
                let o = s
                    .with(1, |h: &PhysicsElementHandle| h.0.clone())
                    .map_err(q)?;
                let v = o.try_borrow().map_err(q)?.world.physics_fixed;
                boolean(s, v)
            }),
        )
        .function(
            "fix",
            f!(|s| {
                let o = s
                    .with(1, |h: &PhysicsElementHandle| h.0.clone())
                    .map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.physics_fixed = true;
                Ok(0)
            }),
        )
        .function(
            "release_fixed",
            f!(|s| {
                let o = s
                    .with(1, |h: &PhysicsElementHandle| h.0.clone())
                    .map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.physics_fixed = false;
                Ok(0)
            }),
        )
        .function(
            "is_breakable",
            f!(|s| {
                let o = s
                    .with(1, |h: &PhysicsElementHandle| h.0.clone())
                    .map_err(q)?;
                let v = o.try_borrow().map_err(q)?.world.physics_breakable;
                boolean(s, v)
            }),
        )
        .function("get_linear_vel", nothing)
        .function("get_angular_vel", nothing)
        .function("get_mass", |s| number(s, 10.0))
        .function("get_density", |s| number(s, 1000.0))
        .function("get_volume", |s| number(s, 0.01))
        .register()?;

    lua.class::<PhysicsJointHandle>("physics_joint")
        .function(
            "get_limits",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsJointHandle| h.0.clone()).map_err(q)?;
                let (lo, hi) = o.try_borrow().map_err(q)?.world.joint_limits;
                s.push_number(f64::from(lo));
                s.push_number(f64::from(hi));
                Ok(2)
            }),
        )
        .function(
            "set_limits",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsJointHandle| h.0.clone()).map_err(q)?;
                let (lo, hi) = (s.number_lenient(2) as f32, s.number_lenient(3) as f32);
                o.try_borrow_mut().map_err(q)?.world.joint_limits = (lo, hi);
                Ok(0)
            }),
        )
        .function(
            "set_max_force_and_velocity",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsJointHandle| h.0.clone()).map_err(q)?;
                let (force, vel) = (s.number_lenient(2) as f32, s.number_lenient(3) as f32);
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.joint_max_force = force;
                o.world.joint_velocity = vel;
                Ok(0)
            }),
        )
        .function(
            "get_max_force_and_velocity",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsJointHandle| h.0.clone()).map_err(q)?;
                let (force, vel) = {
                    let o = o.try_borrow().map_err(q)?;
                    (o.world.joint_max_force, o.world.joint_velocity)
                };
                s.push_number(f64::from(force));
                s.push_number(f64::from(vel));
                Ok(2)
            }),
        )
        .function(
            "get_axis_angle",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsJointHandle| h.0.clone()).map_err(q)?;
                let axis = int(s, 2);
                let angle = o.try_borrow().map_err(q)?.world.door_angle;
                // `ph_door.script` negates `get_axis_angle(0)` for sliders and reads
                // `get_axis_angle(90)` directly for hinged doors.
                number(s, f64::from(if axis == 0 { -angle } else { angle }))
            }),
        )
        .function("get_axes_number", |s| number(s, 1.0))
        .function("get_bone_id", |s| number(s, 0.0))
        .register()?;

    let elem = f!(|s| {
        let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
        s.push_object(PhysicsElementHandle(o))?;
        Ok(1)
    });
    let joint = f!(|s| {
        let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
        s.push_object(PhysicsJointHandle(o))?;
        Ok(1)
    });
    lua.class::<PhysicsShellHandle>("physics_shell")
        .function("get_element_by_bone_name", elem)
        .function("get_element_by_bone_id", elem)
        .function("get_element_by_order", elem)
        .function("get_elements_number", |s| number(s, 1.0))
        .function("get_joint_by_bone_name", joint)
        .function("get_joint_by_bone_id", joint)
        .function("get_joint_by_order", joint)
        .function("get_joints_number", |s| number(s, 1.0))
        .function("apply_force", nothing)
        .function(
            "freeze",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.physics_frozen = true;
                Ok(0)
            }),
        )
        .function(
            "unfreeze",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.physics_frozen = false;
                Ok(0)
            }),
        )
        .function(
            "is_breakable",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                let v = o.try_borrow().map_err(q)?.world.physics_breakable;
                boolean(s, v)
            }),
        )
        .function(
            "is_breaking",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                let v = o.try_borrow().map_err(q)?.world.physics_breaking;
                boolean(s, v)
            }),
        )
        .function(
            "block_breaking",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.break_blocked = true;
                Ok(0)
            }),
        )
        .function(
            "unblock_breaking",
            f!(|s| {
                let o = s.with(1, |h: &PhysicsShellHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.break_blocked = false;
                Ok(0)
            }),
        )
        .register()?;

    lua.class::<PhysicObjectHandle>("CPhysicObject")
        .function(
            "run_anim_forward",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anim_speed = 1.0;
                Ok(0)
            }),
        )
        .function(
            "run_anim_back",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anim_speed = -1.0;
                Ok(0)
            }),
        )
        .function(
            "stop_anim",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anim_speed = 0.0;
                Ok(0)
            }),
        )
        .function(
            "anim_time_get",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                let t = o.try_borrow().map_err(q)?.world.anim_time;
                number(s, f64::from(t))
            }),
        )
        .function(
            "anim_time_set",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anim_time = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "play_bones_sound",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.bones_sound_playing = true;
                Ok(0)
            }),
        )
        .function(
            "stop_bones_sound",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.bones_sound_playing = false;
                Ok(0)
            }),
        )
        .function(
            "set_door_ignore_dynamics",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.door_ignore_dynamics = true;
                Ok(0)
            }),
        )
        .function(
            "unset_door_ignore_dynamics",
            f!(|s| {
                let o = s.with(1, |h: &PhysicObjectHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.door_ignore_dynamics = false;
                Ok(0)
            }),
        )
        .register()?;

    let (r_rocket, w_rocket) = heli_bool_prop!(use_rocket_on_attack);
    let (r_mgun, w_mgun) = heli_bool_prop!(use_mgun_on_attack);
    let (r_sync, w_sync) = heli_bool_prop!(syncronize_rocket);
    let (r_min_m, w_min_m) = heli_float_prop!(min_mgun_dist);
    let (r_max_m, w_max_m) = heli_float_prop!(max_mgun_dist);
    let (r_min_r, w_min_r) = heli_float_prop!(min_rocket_dist);
    let (r_max_r, w_max_r) = heli_float_prop!(max_rocket_dist);
    let (r_t_r, w_t_r) = heli_float_prop!(time_between_rocket_attack);
    let (r_tol, w_tol) = heli_float_prop!(barrel_dir_tolerance);

    let (r_flame, w_flame) = heli_bool_prop!(flame);

    lua.class::<HelicopterHandle>("CHelicopter")
        .property(
            "m_dead",
            f!(|s| {
                let o = heli_of(s)?;
                let dead = o.try_borrow().map_err(q)?.world.heli.state != 0;
                boolean(s, dead)
            }),
            Some(f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.state = i32::from(s.boolean(2));
                Ok(0)
            })),
        )
        .property("m_flame_started", r_flame, w_flame)
        .property("m_use_rocket_on_attack", r_rocket, w_rocket)
        .property("m_use_mgun_on_attack", r_mgun, w_mgun)
        .property("m_syncronize_rocket", r_sync, w_sync)
        .property("m_min_mgun_dist", r_min_m, w_min_m)
        .property("m_max_mgun_dist", r_max_m, w_max_m)
        .property("m_min_rocket_dist", r_min_r, w_min_r)
        .property("m_max_rocket_dist", r_max_r, w_max_r)
        .property("m_time_between_rocket_attack", r_t_r, w_t_r)
        .property("m_barrel_dir_tolerance", r_tol, w_tol)
        .function(
            "GetfHealth",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.health;
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetfHealth",
            f!(|s| {
                let o = heli_of(s)?;
                let v = (s.number_lenient(2) as f32).clamp(0.0, 1.0);
                o.try_borrow_mut().map_err(q)?.world.heli.health = v;
                Ok(0)
            }),
        )
        .function(
            "GetState",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.state;
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetCurrVelocity",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.velocity.magnitude();
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetCurrVelocityVec",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.velocity;
                s.push_object(v)?;
                Ok(1)
            }),
        )
        .function(
            "GetMaxVelocity",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.max_velocity;
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetMaxVelocity",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.max_velocity = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "GetSpeedInDestPoint",
            f!(|s| {
                let o = heli_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.heli.speed_in_dest_point;
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetSpeedInDestPoint",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .heli
                    .speed_in_dest_point = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "SetLinearAcc",
            f!(|s| {
                let o = heli_of(s)?;
                let (fw, bw) = (s.number_lenient(2) as f32, s.number_lenient(3) as f32);
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.linear_acc_fw = fw;
                o.world.heli.linear_acc_bw = bw;
                Ok(0)
            }),
        )
        .function(
            "SetDestPosition",
            f!(|s| {
                let o = heli_of(s)?;
                let p = s.get::<Fvector>(2).map_err(q)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.dest_position = Some(p);
                o.world.heli.patrol_path.clear();
                o.world.heli.round_center = None;
                Ok(0)
            }),
        )
        .function(
            "GetDistanceToDestPosition",
            f!(|s| {
                let o = heli_of(s)?;
                let o = o.try_borrow().map_err(q)?;
                let pos = o.position();
                let d = o
                    .world
                    .heli
                    .dest_position
                    .map_or(0.0, |dest| pos.distance_to(dest));
                number(s, f64::from(d))
            }),
        )
        .function(
            "SetEnemy",
            f!(|s| {
                let o = heli_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                if let Some(target) = object_arg(s, 2) {
                    o.world.heli.enemy_id = target.try_borrow().map_err(q)?.desc.id;
                    o.world.heli.enemy_pos = None;
                } else if let Ok(p) = s.get::<Fvector>(2) {
                    o.world.heli.enemy_id = 0xFFFF;
                    o.world.heli.enemy_pos = Some(p);
                } else {
                    o.world.heli.enemy_id = 0xFFFF;
                    o.world.heli.enemy_pos = None;
                }
                Ok(0)
            }),
        )
        .function(
            "ClearEnemy",
            f!(|s| {
                let o = heli_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.enemy_id = 0xFFFF;
                o.world.heli.enemy_pos = None;
                Ok(0)
            }),
        )
        .function(
            "LookAtPoint",
            f!(|s| {
                let o = heli_of(s)?;
                let look = if s.boolean(3) {
                    s.get::<Fvector>(2).ok()
                } else {
                    None
                };
                o.try_borrow_mut().map_err(q)?.world.heli.look_point = look;
                Ok(0)
            }),
        )
        .function(
            "GotoPatrolByPatrolPath",
            f!(|s| {
                let o = heli_of(s)?;
                let path = s.string_lenient(2);
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.patrol_path = path;
                o.world.heli.round_center = None;
                Ok(0)
            }),
        )
        .function(
            "GoPatrolByPatrolPath",
            f!(|s| {
                let o = heli_of(s)?;
                let path = s.string_lenient(2);
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.patrol_path = path;
                o.world.heli.round_center = None;
                Ok(0)
            }),
        )
        .function(
            "GoPatrolByRoundPath",
            f!(|s| {
                let o = heli_of(s)?;
                let center = s.get::<Fvector>(2).unwrap_or_default();
                let radius = s.number_lenient(3) as f32;
                let dir = s.boolean(4);
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.round_center = Some((center, radius, dir));
                o.world.heli.patrol_path.clear();
                Ok(0)
            }),
        )
        .function("isVisible", |s| boolean(s, true))
        .function(
            "GetRealAltitude",
            f!(|s| {
                let o = heli_of(s)?;
                let y = o.try_borrow().map_err(q)?.desc.position[1];
                number(s, f64::from(y.max(0.0)))
            }),
        )
        .function(
            "GetCurrAltitude",
            f!(|s| {
                let o = heli_of(s)?;
                let y = o.try_borrow().map_err(q)?.desc.position[1];
                number(s, f64::from(y.max(0.0)))
            }),
        )
        .function(
            "SetCurrAltitude",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.desc.position[1] = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "SetCurrVelocity",
            f!(|s| {
                let o = heli_of(s)?;
                let spd = s.number_lenient(2) as f32;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.max_velocity = spd.max(1.0);
                let d = Fvector::new(
                    o.desc.direction[0],
                    o.desc.direction[1],
                    o.desc.direction[2],
                )
                .normalize_safe();
                o.world.heli.velocity = Fvector::new(d.x * spd, d.y * spd, d.z * spd);
                Ok(0)
            }),
        )
        .function(
            "SetState",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.state = int(s, 2);
                Ok(0)
            }),
        )
        .function(
            "PrepareDie",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.flame = true;
                Ok(0)
            }),
        )
        .function(
            "TurnLighting",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.lighting = s.boolean(2);
                Ok(0)
            }),
        )
        .function(
            "TurnEngineSound",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.engine_sound = s.boolean(2);
                Ok(0)
            }),
        )
        .function(
            "StartFlame",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.flame = true;
                Ok(0)
            }),
        )
        .function(
            "Die",
            f!(|s| {
                let o = heli_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.health = 0.0;
                o.world.heli.state = 1;
                Ok(0)
            }),
        )
        .function(
            "Explode",
            f!(|s| {
                let o = heli_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.heli.health = 0.0;
                o.world.heli.state = 1;
                o.world.heli.exploded = true;
                Ok(0)
            }),
        )
        .function(
            "UseFireTrail",
            f!(|s| {
                let o = heli_of(s)?;
                if s.top() >= 2 {
                    o.try_borrow_mut().map_err(q)?.world.heli.use_fire_trail = s.boolean(2);
                    Ok(0)
                } else {
                    let v = o.try_borrow().map_err(q)?.world.heli.use_fire_trail;
                    boolean(s, v)
                }
            }),
        )
        .function(
            "SetFireTrailLength",
            f!(|s| {
                let o = heli_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.heli.fire_trail_length =
                    s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .register()?;

    register_car(lua)?;

    lua.class::<ScriptHit>("hit")
        .constructor(|s| Ok(s.get::<ScriptHit>(2).unwrap_or_default()))
        .property(
            "power",
            f!(|s| number(s, f64::from(s.get::<ScriptHit>(1).map_err(q)?.power))),
            Some(f!(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |h: &mut ScriptHit| h.power = v).map_err(q)?;
                Ok(0)
            })),
        )
        .property(
            "impulse",
            f!(|s| number(s, f64::from(s.get::<ScriptHit>(1).map_err(q)?.impulse))),
            Some(f!(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |h: &mut ScriptHit| h.impulse = v)
                    .map_err(q)?;
                Ok(0)
            })),
        )
        .property(
            "type",
            f!(|s| number(s, f64::from(s.get::<ScriptHit>(1).map_err(q)?.hit_type))),
            Some(f!(|s| {
                let v = int(s, 2);
                s.with_mut(1, |h: &mut ScriptHit| h.hit_type = v)
                    .map_err(q)?;
                Ok(0)
            })),
        )
        .property(
            "direction",
            f!(|s| {
                let v = s.get::<ScriptHit>(1).map_err(q)?.direction;
                s.push_object(v)?;
                Ok(1)
            }),
            Some(f!(|s| {
                let v = s.get::<Fvector>(2).unwrap_or_default();
                s.with_mut(1, |h: &mut ScriptHit| h.direction = v)
                    .map_err(q)?;
                Ok(0)
            })),
        )
        .property(
            "draftsman",
            f!(|s| {
                let who = s.get::<ScriptHit>(1).map_err(q)?.draftsman;
                match who {
                    Some(who) => {
                        s.push_object(ObjectHandle(who))?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
            Some(f!(|s| {
                let who = object_arg(s, 2);
                s.with_mut(1, |h: &mut ScriptHit| h.draftsman = who)
                    .map_err(q)?;
                Ok(0)
            })),
        )
        .function(
            "bone",
            f!(|s| {
                let name = s.string_lenient(2);
                s.with_mut(1, |h: &mut ScriptHit| h.bone_name = name)
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .register()?;

    register_entity_actions(lua)
}

fn car_of(s: &Stack) -> Result<ObjectRef, String> {
    s.with(1, |h: &CarHandle| h.0.clone()).map_err(q)
}

fn register_car(lua: &mut Lua) -> Result<(), String> {
    lua.class::<CarHandle>("CCar")
        .constant("eWpnDesiredDir", 1.0)
        .constant("eWpnDesiredPos", 2.0)
        .constant("eWpnActivate", 3.0)
        .constant("eWpnFire", 4.0)
        .constant("eWpnAutoFire", 5.0)
        .constant("eWpnToDefaultDir", 6.0)
        .function(
            "Action",
            f!(|s| {
                let o = car_of(s)?;
                let (cmd, val) = (int(s, 2), int(s, 3) != 0);
                let mut o = o.try_borrow_mut().map_err(q)?;
                match cmd {
                    3 => o.world.car.wpn_active = val,
                    4 => o.world.car.wpn_fire = val,
                    5 => o.world.car.wpn_auto_fire = val,
                    6 => o.world.car.desired_pos = None,
                    _ => {}
                }
                Ok(0)
            }),
        )
        .function(
            "SetParam",
            f!(|s| {
                let o = car_of(s)?;
                let cmd = int(s, 2);
                let v = s.get::<Fvector>(3).unwrap_or_default();
                let mut o = o.try_borrow_mut().map_err(q)?;
                if cmd == 1 {
                    o.world.car.desired_dir = v;
                } else if cmd == 2 {
                    o.world.car.desired_pos = Some(v);
                }
                Ok(0)
            }),
        )
        .function("CanHit", |s| boolean(s, true))
        .function("FireDirDiff", |s| number(s, 0.0))
        .function(
            "IsObjectVisible",
            f!(|s| {
                let o = car_of(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                let (cpos, tpos, dead) = (
                    o.try_borrow().map_err(q)?.position(),
                    target.try_borrow().map_err(q)?.position(),
                    target.try_borrow().map_err(q)?.dead,
                );
                boolean(s, !dead && cpos.distance_to(tpos) <= 150.0)
            }),
        )
        .function(
            "HasWeapon",
            f!(|s| {
                let o = car_of(s)?;
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                let has = sec.contains("btr")
                    || s.core().is_some_and(|c| {
                        let sys = c.system_ini();
                        let sys = sys.borrow();
                        sys.line_exist(&sec, "mounted_weapon_definition")
                    });
                boolean(s, has)
            }),
        )
        .function(
            "GetfHealth",
            f!(|s| {
                let o = car_of(s)?;
                let h = o.try_borrow().map_err(q)?.world.car.health;
                number(s, f64::from(h))
            }),
        )
        .function(
            "SetfHealth",
            f!(|s| {
                let o = car_of(s)?;
                let h = (s.number_lenient(2) as f32).clamp(0.0, 1.0);
                o.try_borrow_mut().map_err(q)?.world.car.health = h;
                Ok(0)
            }),
        )
        .function(
            "SetExplodeTime",
            f!(|s| {
                let o = car_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.car.explode_time =
                    f64_to_u32(s.number_lenient(2));
                Ok(0)
            }),
        )
        .function(
            "Explode",
            f!(|s| {
                let o = car_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.car.health = 0.0;
                o.world.car.exploded = true;
                Ok(0)
            }),
        )
        .function(
            "CarExplode",
            f!(|s| {
                let o = car_of(s)?;
                let mut o = o.try_borrow_mut().map_err(q)?;
                o.world.car.health = 0.0;
                o.world.car.exploded = true;
                Ok(0)
            }),
        )
        .function(
            "CurrentVel",
            f!(|s| {
                let o = car_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.car.velocity;
                s.push_object(v)?;
                Ok(1)
            }),
        )
        .function(
            "GetFuel",
            f!(|s| {
                let o = car_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.car.fuel;
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetFuel",
            f!(|s| {
                let o = car_of(s)?;
                o.try_borrow_mut().map_err(q)?.world.car.fuel = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "GetFuelTank",
            f!(|s| {
                let o = car_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.car.fuel_tank;
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetFuelConsumption",
            f!(|s| {
                let o = car_of(s)?;
                let v = o.try_borrow().map_err(q)?.world.car.fuel_consumption;
                number(s, f64::from(v))
            }),
        )
        .register()
}

fn register_entity_actions(lua: &mut Lua) -> Result<(), String> {
    lua.class::<MoveAction>("move")
        .constructor(|s| {
            let mut m = MoveAction {
                vertex_id: 0xFFFF_FFFF,
                target_id: 0xFFFF,
                ..MoveAction::default()
            };
            let top = s.top();
            if top >= 5
                && matches!(s.value(2), Value::Number(_))
                && matches!(s.value(3), Value::Number(_))
                && matches!(s.value(4), Value::Number(_))
            {
                // Stalker 4/5-arg: `move(body, move_type, path_type, target[, speed])`.
                m.body_state = int(s, 2);
                m.move_type = int(s, 3);
                m.path_type = int(s, 4);
                if let Ok(p) = s.get::<Fvector>(5) {
                    m.dest_position = Some(p);
                } else if let Ok(name) = s.with(5, |p: &crate::exports_patrol::ScriptPatrol| {
                    p.name().to_owned()
                }) {
                    m.patrol_path = name;
                } else if let Some(obj) = object_arg(s, 5)
                    && let Ok(o) = obj.try_borrow()
                {
                    m.target_id = o.desc.id;
                    m.dest_position = Some(o.position());
                }
                if top >= 6 {
                    m.speed = s.number_lenient(6) as f32;
                }
            } else if top >= 4
                && matches!(s.value(2), Value::Number(_))
                && matches!(s.value(3), Value::Number(_))
                && let Ok(p) = s.get::<Fvector>(4)
            {
                // Monster vertex+pos: `move(act_type, vertex_id, position[, dist])`.
                m.move_type = int(s, 2);
                m.vertex_id = f64_to_u32(s.number_lenient(3));
                m.dest_position = Some(p);
            } else {
                if top >= 2 {
                    m.move_type = int(s, 2);
                    m.input_flags = m.move_type;
                }
                if let Ok(p) = s.get::<Fvector>(3) {
                    m.dest_position = Some(p);
                } else if let Ok(name) = s.with(3, |p: &crate::exports_patrol::ScriptPatrol| {
                    p.name().to_owned()
                }) {
                    m.patrol_path = name;
                } else if let Some(obj) = object_arg(s, 3)
                    && let Ok(o) = obj.try_borrow()
                {
                    m.target_id = o.desc.id;
                    m.dest_position = Some(o.position());
                } else if top >= 3 && matches!(s.value(3), Value::Number(_)) {
                    // Car driving: `move(input_flags, speed)`.
                    m.speed = s.number_lenient(3) as f32;
                }
            }
            Ok(m)
        })
        .function(
            "body",
            f!(|s| {
                let v = int(s, 2);
                s.with_mut(1, |m: &mut MoveAction| m.body_state = v)
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "move",
            f!(|s| {
                let v = int(s, 2);
                s.with_mut(1, |m: &mut MoveAction| m.move_type = v)
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "path",
            f!(|s| {
                let v = int(s, 2);
                s.with_mut(1, |m: &mut MoveAction| m.path_type = v)
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "object",
            f!(|s| {
                if let Some(obj) = object_arg(s, 2)
                    && let Ok(o) = obj.try_borrow()
                {
                    let (id, pos) = (o.desc.id, o.position());
                    s.with_mut(1, |m: &mut MoveAction| {
                        m.target_id = id;
                        m.dest_position = Some(pos);
                    })
                    .map_err(q)?;
                }
                Ok(0)
            }),
        )
        .function(
            "patrol",
            f!(|s| {
                let name = s
                    .with(2, |p: &crate::exports_patrol::ScriptPatrol| {
                        p.name().to_owned()
                    })
                    .unwrap_or_else(|_| s.string_lenient(2));
                s.with_mut(1, |m: &mut MoveAction| m.patrol_path = name)
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "position",
            f!(|s| {
                let p = s.get::<Fvector>(2).map_err(q)?;
                s.with_mut(1, |m: &mut MoveAction| m.dest_position = Some(p))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "input",
            f!(|s| {
                let (flags, spd) = (int(s, 2), s.number_lenient(3) as f32);
                s.with_mut(1, |m: &mut MoveAction| {
                    m.input_flags = flags;
                    m.speed = spd;
                })
                .map_err(q)?;
                Ok(0)
            }),
        )
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<AnimAction>("anim")
        .constructor(|s| {
            let mut a = AnimAction::default();
            match s.value(2) {
                Value::Str(name) => a.anim_name = name,
                Value::Number(t) => a.anim_type = f64_to_i32(t),
                _ => {}
            }
            Ok(a)
        })
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<LookAction>("look")
        .constructor(|s| {
            let mut l = LookAction::default();
            if s.top() >= 2 {
                l.sight_type = int(s, 2);
            }
            if let Ok(v) = s.get::<Fvector>(3) {
                l.direction = v;
            } else if let Some(obj) = object_arg(s, 3)
                && let Ok(o) = obj.try_borrow()
            {
                l.target_id = o.desc.id;
            }
            Ok(l)
        })
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<ObjectItemAction>("object")
        .constructor(|s| {
            let mut o = ObjectItemAction::default();
            if let Value::Str(item) = s.value(2) {
                o.item_name = item;
                o.action_type = int(s, 3);
            } else if let Some(obj) = object_arg(s, 2) {
                if let Ok(obj) = obj.try_borrow() {
                    o.item_name = obj.desc.section.clone();
                }
                o.action_type = int(s, 3);
            }
            Ok(o)
        })
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<ActionCond>("cond")
        .constructor(|s| {
            Ok(ActionCond {
                flags: if s.top() >= 2 { int(s, 2) } else { 0 },
                duration_ms: if s.top() >= 3 {
                    s.number_lenient(3)
                } else {
                    0.0
                },
            })
        })
        .register()?;

    lua.class::<MonsterAct>("act")
        .constructor(|s| {
            let mut a = MonsterAct {
                act_type: if s.top() >= 2 { int(s, 2) } else { 0 },
                target_id: 0xFFFF,
            };
            if let Some(obj) = object_arg(s, 3)
                && let Ok(o) = obj.try_borrow()
            {
                a.target_id = o.desc.id;
            }
            Ok(a)
        })
        .register()?;

    lua.class::<ParticleAction>("particle")
        .constructor(|s| {
            Ok(ParticleAction {
                name: s.string_lenient(2),
                bone: s.string_lenient(3),
                looped: s.boolean(5),
            })
        })
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<SoundAction>("sound")
        .constructor(|s| {
            Ok(SoundAction {
                name: s.string_lenient(2),
                bone: s.string_lenient(3),
            })
        })
        .function("completed", |s| boolean(s, true))
        .register()?;

    lua.class::<EntityAction>("entity_action")
        .constructor(|s| {
            let mut act = s.get::<EntityAction>(2).unwrap_or_default();
            for idx in 2..=s.top() {
                apply_sub_action(&mut act, s, idx);
            }
            Ok(act)
        })
        .function(
            "set_action",
            f!(|s| {
                let mut current = s.get::<EntityAction>(1).map_err(q)?;
                for idx in 2..=s.top() {
                    apply_sub_action(&mut current, s, idx);
                }
                s.put(1, current).map_err(q)?;
                Ok(0)
            }),
        )
        .function("all", |s| boolean(s, true))
        .function("completed", |s| boolean(s, true))
        .function("move", |s| boolean(s, true))
        .function("watch", |s| boolean(s, true))
        .function("look", |s| boolean(s, true))
        .function("anim", |s| boolean(s, true))
        .function("sound", |s| boolean(s, true))
        .function("particle", |s| boolean(s, true))
        .function("object", |s| boolean(s, true))
        .function("time", |s| boolean(s, true))
        .register()
}

fn apply_sub_action(out: &mut EntityAction, s: &Stack, idx: i32) {
    if let Ok(m) = s.get::<MoveAction>(idx) {
        out.movement = Some(m);
    } else if let Ok(a) = s.get::<AnimAction>(idx) {
        out.animation = Some(a);
    } else if let Ok(l) = s.get::<LookAction>(idx) {
        out.watch = Some(l);
    } else if let Ok(o) = s.get::<ObjectItemAction>(idx) {
        out.object_action = Some(o);
    } else if let Ok(a) = s.get::<MonsterAct>(idx) {
        out.monster_act = Some(a);
    } else if let Ok(p) = s.get::<ParticleAction>(idx) {
        out.particle = Some(p);
    } else if let Ok(snd) = s.get::<SoundAction>(idx) {
        out.sound = Some(snd);
    } else if let Ok(c) = s.get::<ActionCond>(idx) {
        out.condition = Some(c);
    }
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;

    #[test]
    fn doors_lamps_helicopters_hits_and_time_exports_work() {
        let (mut eng, log) = engine(&[
            (
                "configs/system.ltx",
                "[actor]\nclass = O_ACTOR\n[door]\nclass = O_PHYS_S\n[heli]\nclass = C_HLCP_S\n",
            ),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "scripts/_g.script",
                "callback = { hit = 4, death = 8 } function start_game_callback() end",
            ),
        ]);
        eng.start();
        assert_eq!(eng.start_game(), Ok(()), "{:?}", log.borrow());
        for (id, name, section) in [
            (0, "actor", "actor"),
            (1, "door", "door"),
            (2, "heli", "heli"),
        ] {
            eng.spawn_object(ObjectSpawn {
                id,
                name: name.into(),
                section: section.into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        }
        let res = eng
            .lua()
            .run_str(
                "local actor = level.object_by_id(0)
                 local door = level.object_by_id(1)
                 local heli = level.object_by_id(2):get_helicopter()
                 local sh = door:get_physics_shell()
                 local j = sh:get_joint_by_bone_name('door')
                 local lo, hi = j:get_limits(0, 0, 0)
                 j:set_max_force_and_velocity(2100, -3, 0)
                 door:get_hanging_lamp():turn_off()
                 heli:SetDestPosition(vector():set(10, 30, 40))
                 level.change_game_time(0, 4, 30)
                 local h = hit()
                 h.power = 0.25
                 h.draftsman = actor
                 door:hit(h)
                 return lo, hi > 1.5, door:id(), heli:GetDistanceToDestPosition() > 40, level.get_time_hours(), actor:fov() > 50",
            )
            .unwrap();
        assert_eq!(
            res,
            vec![
                Value::Number(0.0),
                Value::Bool(true),
                Value::Number(1.0),
                Value::Bool(true),
                Value::Number(4.0),
                Value::Bool(true),
            ]
        );
    }

    #[test]
    fn level_change_preserves_binder_saved_packet_and_alife_state() {
        use super::LevelChange;

        let (mut eng, log) = engine(&[
            (
                "configs/system.ltx",
                "[actor]\nclass = O_ACTOR\nscript_binding = bnd.init\n",
            ),
            ("configs/alife.ltx", "[alife]\n"),
            ("scripts/_g.script", "function start_game_callback() end"),
            (
                "scripts/bnd.script",
                "saved_val = 0
                 class 'ab' (object_binder)
                 function ab:__init(o) super(o) self.v = 0 end
                 function ab:save(p) p:w_u32(self.v) end
                 function ab:load(r) self.v = r:r_u32() saved_val = self.v end
                 function init(o) local b = ab(o) b.v = 12345 o:bind_object(b) end",
            ),
        ]);
        eng.start();
        eng.set_level_name("zaton");
        assert_eq!(eng.start_game(), Ok(()), "{:?}", log.borrow());
        eng.spawn_object(ObjectSpawn {
            id: 0,
            name: "actor".into(),
            section: "actor".into(),
            ..ObjectSpawn::default()
        })
        .unwrap();
        eng.alife().unwrap().give_info(0, "pilot_paid");

        let actor_after = eng.change_level(&LevelChange {
            changer_id: 1,
            dest_level: "jupiter".into(),
            game_vertex_id: 0,
            level_vertex_id: 0,
            position: [10.0, 2.0, -30.0],
            angles: [0.0, 1.5, 0.0],
            silent: true,
            invitation: String::new(),
        });
        assert!(actor_after.is_some());
        let seen = eng
            .lua()
            .run_str(
                "return level.name(), bnd.saved_val, level.object_by_id(0):has_info('pilot_paid')",
            )
            .unwrap();
        assert_eq!(
            seen,
            vec![
                Value::Str("jupiter".into()),
                Value::Number(12345.0),
                Value::Bool(true),
            ]
        );
    }

    #[test]
    fn net_packet_r_vec3_mutates_destination_vector_in_place() {
        let (mut eng, log) = engine(&[
            ("configs/system.ltx", "[actor]\nclass = O_ACTOR\n"),
            ("configs/alife.ltx", "[alife]\n"),
            ("scripts/lua_help.script", ""),
            ("scripts/_g.script", "function start_game_callback() end"),
        ]);
        eng.start();
        assert!(log.borrow().is_empty(), "{:?}", log.borrow());
        let seen = eng
            .lua()
            .run_str(
                "local p = net_packet()
                 p:w_vec3(vector():set(1.5, -2.0, 3.25))
                 p:r_seek(0)
                 local out = vector()
                 p:r_vec3(out)
                 return out.x, out.y, out.z",
            )
            .unwrap();
        assert_eq!(
            seen,
            vec![Value::Number(1.5), Value::Number(-2.0), Value::Number(3.25),]
        );
    }

    #[test]
    fn labx8_doors_and_helicopter_flight_fire_callbacks() {
        let (mut eng, log) = engine(&[
            (
                "configs/system.ltx",
                "[actor]\nclass = O_ACTOR\n[door]\nclass = O_PHYS_S\n[heli]\nclass = C_HLCP_S\n",
            ),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "scripts/_g.script",
                "callback = { script_animation = 21, helicopter_on_point = 12, helicopter_on_hit = 13 }
                 function start_game_callback() end",
            ),
        ]);
        eng.start();
        assert_eq!(eng.start_game(), Ok(()), "{:?}", log.borrow());
        for (id, name, section) in [
            (0, "actor", "actor"),
            (1, "x8_door", "door"),
            (2, "stingray", "heli"),
        ] {
            eng.spawn_object(ObjectSpawn {
                id,
                name: name.into(),
                section: section.into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        }
        eng.lua()
            .run_str(
                "anim_done = false
                 heli_wp = -999
                 heli_hit_who = -1
                 local door = level.object_by_id(1)
                 door:set_callback(callback.script_animation, function(is_end) anim_done = is_end end)
                 door:get_physics_object():run_anim_forward()
                 local hobj = level.object_by_id(2)
                 hobj:set_callback(callback.helicopter_on_point, function(dist, pos, idx) heli_wp = idx end)
                 hobj:set_callback(callback.helicopter_on_hit, function(pwr, imp, htype, who) heli_hit_who = who end)
                 local heli = hobj:get_helicopter()
                 heli:SetMaxVelocity(25)
                 heli:SetDestPosition(vector():set(0, 10, 20))
                 local h = hit()
                 h.power = 0.2
                 h.draftsman = level.object_by_id(0)
                 hobj:hit(h)",
            )
            .unwrap();
        for _ in 0..30 {
            eng.core().update_world_objects(200);
        }
        let res = eng
            .lua()
            .run_str(
                "local heli = level.object_by_id(2):get_helicopter()
                 return anim_done, heli_wp, heli_hit_who, heli:GetfHealth() < 0.85, heli.m_dead",
            )
            .unwrap();
        assert_eq!(
            res,
            vec![
                Value::Bool(true),
                Value::Number(-1.0),
                Value::Number(0.0),
                Value::Bool(true),
                Value::Bool(false),
            ]
        );
    }

    #[test]
    fn cam_effectors_load_anm_evaluate_pose_and_fire_callback() {
        use crate::engine::{DiskHost, Engine};
        use noolith_data::anm::CameraPose;
        use noolith_data::file_io::write_file_atomic;
        use noolith_data::game::post_process::SHAPE_LINE;

        let root = std::env::temp_dir().join(format!("noolith-cam-eff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write_str = |p: &str, s: &str| write_file_atomic(&root.join(p), s.as_bytes()).unwrap();
        write_str("configs/system.ltx", "[actor]\nclass = O_ACTOR\n");
        write_str("configs/alife.ltx", "[alife]\n");
        write_str("scripts/lua_help.script", "");
        write_str(
            "scripts/_g.script",
            "done_count = 0 function start_game_callback() end function on_cam_done() done_count = done_count + 1 end",
        );

        let mut inner = Vec::new();
        inner.extend_from_slice(b"cutscene\0");
        inner.extend_from_slice(&0i32.to_le_bytes());
        inner.extend_from_slice(&30i32.to_le_bytes());
        inner.extend_from_slice(&30.0f32.to_le_bytes());
        inner.extend_from_slice(&5u16.to_le_bytes());
        for &target in &[4.0f32, 6.0, 8.0, 0.0, 0.0, 0.0] {
            inner.push(1);
            inner.push(1);
            inner.extend_from_slice(&2u16.to_le_bytes());
            for &(t, v) in &[(0.0f32, 0.0f32), (1.0, target)] {
                inner.extend_from_slice(&v.to_le_bytes());
                inner.extend_from_slice(&t.to_le_bytes());
                inner.push(SHAPE_LINE);
                for _ in 0..7 {
                    inner.extend_from_slice(&32768u16.to_le_bytes());
                }
            }
        }
        let mut anm = Vec::new();
        anm.extend_from_slice(&0x1100u32.to_le_bytes());
        anm.extend_from_slice(&(inner.len() as u32).to_le_bytes());
        anm.extend_from_slice(&inner);
        write_file_atomic(&root.join("anims/camera_effects/test_cut.anm"), &anm).unwrap();

        let host = DiskHost::default();
        let mut eng = Engine::new(Box::new(host), &root.to_string_lossy());
        eng.start();
        assert_eq!(eng.start_game(), Ok(()));
        let actor = eng
            .spawn_object(ObjectSpawn {
                id: 0,
                name: "actor".into(),
                section: "actor".into(),
                ..ObjectSpawn::default()
            })
            .unwrap();

        let res = eng
            .lua()
            .run_str(
                "level.set_weather('default_clear', true)
                 local ok = level.start_weather_fx_from_time('fx_surge_day_3', 420.5)
                 level.add_cam_effector2('camera_effects\\\\test_cut.anm', 210408, false, 'on_cam_done', 48)
                 return ok, level.is_wfx_playing(), level.get_weather(), level.get_wfx_time(), level.game_id(), verify_if_thread_is_running()",
            )
            .unwrap();
        assert_eq!(
            res,
            vec![
                Value::Bool(true),
                Value::Bool(true),
                Value::Str("fx_surge_day_3".into()),
                Value::Number(420.5),
                Value::Number(1.0),
                Value::Bool(true),
            ]
        );
        assert!(eng.has_cam_effectors());
        let _ = actor;
        eng.update_alife(250);
        eng.update_alife(250);
        let mid = eng.apply_cam_effectors(CameraPose::default());
        assert!((mid.position[0] - 2.0).abs() < 1e-3 && (mid.position[2] - 4.0).abs() < 1e-3);
        assert_eq!(mid.fov, 48.0);
        for _ in 0..3 {
            eng.update_alife(200);
        }
        assert!(!eng.has_cam_effectors());
        assert_eq!(
            eng.lua().run_str("return done_count").unwrap(),
            vec![Value::Number(1.0)]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn soc_trader_car_articles_tasks_and_list_wnd_work() {
        let (mut eng, log) = engine(&[
            (
                "configs/system.ltx",
                "[actor]\nclass = O_ACTOR\ncommunity = actor\n[m_trader]\nclass = AI_TRD_S\n[m_btr]\nclass = C_NIVA\nmounted_weapon_definition = wpn\n[info_portions]\nfiles = infos\n[encyclopedia]\nfiles = enc\n[game_relations]\ncommunities = actor, 0, stalker, 1\nattitude_neutal_threshold = -400\nattitude_friend_threshold = 500\n",
            ),
            ("configs/alife.ltx", "[alife]\n"),
            (
                "configs/gameplay/enc.xml",
                "<xml><article id=\"art_sid\" name=\"Sidorovich\" group=\"Diary\" article_type=\"journal\"><text>sid_note</text></article></xml>",
            ),
            (
                "configs/gameplay/infos.xml",
                "<xml><info_portion id=\"inf_sid\"><article>art_sid</article><task>soc_single_obj</task></info_portion></xml>",
            ),
            (
                "configs/gameplay/game_tasks.xml",
                "<xml><game_task id=\"soc_single_obj\" prio=\"1\"><title>Sid Job</title><objective><text>Talk</text><function_complete>soc_t.chk</function_complete></objective></game_task></xml>",
            ),
            (
                "scripts/_g.script",
                "callback = { article_info = 5, task_state = 7, trader_global_anim_request = 14, trader_head_anim_request = 15, trader_sound_end = 16 }\nfunction start_game_callback() end",
            ),
            (
                "scripts/soc_t.script",
                "seen_art = ''\nseen_obj_idx = -1\nseen_task_cb = -1\ntrader_evs = 0\nfunction chk(id, obj_idx) seen_obj_idx = obj_idx return true end",
            ),
        ]);
        eng.start();
        assert_eq!(eng.start_game(), Ok(()), "{:?}", log.borrow());
        for (id, name, section) in [
            (0, "actor", "actor"),
            (1, "escape_trader", "m_trader"),
            (2, "esc_btr", "m_btr"),
        ] {
            eng.spawn_object(ObjectSpawn {
                id,
                name: name.into(),
                section: section.into(),
                ..ObjectSpawn::default()
            })
            .unwrap();
        }
        let res = eng
            .lua()
            .run_str(
                "local actor = level.object_by_id(0)
                 local trd = level.object_by_id(1)
                 local btr = level.object_by_id(2):get_car()
                 actor:set_callback(callback.article_info, function(npc, grp, nm, tp) soc_t.seen_art = grp .. ':' .. nm .. ':' .. tp end)
                 actor:set_callback(callback.task_state, function(t, o, s) soc_t.seen_task_cb = o:get_idx() end)
                 trd:set_callback(callback.trader_global_anim_request, function() soc_t.trader_evs = soc_t.trader_evs + 1 end)
                 trd:set_callback(callback.trader_sound_end, function() soc_t.trader_evs = soc_t.trader_evs + 10 end)
                 trd:set_trader_global_anim('idle')
                 trd:set_trader_sound('hello', 'talk_0')
                 actor:give_info_portion('inf_sid')
                 btr:Action(CCar.eWpnActivate, 1)
                 btr:SetParam(CCar.eWpnDesiredPos, vector():set(5, 0, 10))
                 class 'my_item' (CUIListItemEx)
                 function my_item:__init(lbl) super() self.lbl = lbl self:SetTextColor(255, 200, 180, 120) end
                 local lw = CUIListWnd()
                 local it = my_item('save1')
                 local added = lw:AddItem(it)
                 lw:SetFocusedItem(0)
                 local sel = lw:GetSelectedItem()
                 local got = lw:GetItem(sel)
                 local unset_comm = alife():actor():community()
                 actor:set_character_community('actor', 0, 0)
                 local se_comm = alife():actor():community()
                 return soc_t.seen_art, soc_t.seen_task_cb, btr:HasWeapon(), added, sel, got.lbl, unset_comm, se_comm",
            )
            .unwrap();
        assert_eq!(
            res,
            vec![
                Value::Str("Diary:Sidorovich:1".into()),
                Value::Number(0.0),
                Value::Bool(true),
                Value::Bool(true),
                Value::Number(0.0),
                Value::Str("save1".into()),
                Value::Number(-1.0),
                Value::Str("actor".into()),
            ]
        );
        eng.core().update_tasks();
        assert_eq!(
            eng.lua().run_str("return soc_t.seen_obj_idx").unwrap(),
            vec![Value::Number(0.0)]
        );
    }
}
