//! Anomaly / X-Ray Monolith scripting classes, namespaces, and `game_object`
//! extensions (`CInventoryItem`, `CWeapon`, `CCustomOutfit`, `CHelmet`,
//! `CEatableItem`, `CWeaponAmmo`, `CInventoryOwner`, `CActor`,
//! `CActorCondition`, `ScriptLight`, `ScriptGlow`, `ray_pick`, `cast_*`,
//! belt/ruck/slot/ammo/uses helpers, `weather.*`, `hud_adjust.*`, `game.*`,
//! `level.*`, `main_hud_shown()`, plus post-process `color`/`noise`/`duality`/
//! `effector_params`/`effector`).

use crate::engine::Core;
use crate::engine_class::{ClassBuilder, ScriptClass};
use crate::exports::{QUIET, quiet};
use crate::exports_game::namespace_function;
use crate::exports_objects::{ObjectHandle, this};
use crate::exports_world::{ArtefactHandle, CarHandle, HelicopterHandle, PhysicObjectHandle};
use crate::ffi::*;
use crate::game_object::ObjectRef;
use crate::math::{Fcolor, Fvector, Fvector2};
use crate::server_objects::Kind;
use crate::state::{Lua, Stack, Value};
use noolith_data::cpp::{clamp_f32, f64_to_i32, f64_to_u32};
use noolith_data::game::actor::Place;
use noolith_data::game::items::{ItemKind, MAX_SLOT_COUNT, NO_SLOT, item_kind_of_class};
use noolith_data::ini::Ini;
use noolith_data::text::atof;
use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::rc::Weak;

const ACTOR_ID: u16 = 0;

/// Per-object state for Anomaly item/weapon/actor overrides.
#[derive(Clone, Debug)]
pub struct AnomalyObjectState {
    pub weight_override: Option<f32>,
    pub cost_override: Option<f32>,
    pub remaining_uses: Option<i32>,
    pub max_uses: Option<i32>,
    pub can_take: bool,
    pub can_trade: bool,
    pub remove_after_use: bool,
    pub weapon_state: i32,
    pub weapon_misfire: bool,
    pub weapon_zoom_factor: f32,
    pub mag_size_override: Option<i32>,
    pub prop_overrides: BTreeMap<String, f32>,
    pub actor_jump_speed: f32,
    pub actor_sprint_koef: f32,
    pub actor_run_coef: f32,
    pub actor_runback_coef: f32,
}

impl Default for AnomalyObjectState {
    fn default() -> Self {
        Self {
            weight_override: None,
            cost_override: None,
            remaining_uses: None,
            max_uses: None,
            can_take: true,
            can_trade: true,
            remove_after_use: true,
            weapon_state: 0,
            weapon_misfire: false,
            weapon_zoom_factor: 67.5,
            mag_size_override: None,
            prop_overrides: BTreeMap::new(),
            actor_jump_speed: 6.0,
            actor_sprint_koef: 2.6,
            actor_run_coef: 2.1,
            actor_runback_coef: 1.8,
        }
    }
}

/// Script-spawned dynamic point/spot light (`ScriptLight`).
#[derive(Clone, Debug)]
pub struct ScriptLightState {
    pub enabled: bool,
    pub light_type: i32,
    pub range: f32,
    pub shadow: bool,
    pub lanim: String,
    pub lanim_brightness: f32,
    pub volumetric: bool,
    pub volumetric_quality: f32,
    pub volumetric_intensity: f32,
    pub volumetric_distance: f32,
    pub hud_mode: bool,
    pub color: Fcolor,
    pub texture: String,
    pub position: Fvector,
    pub direction: Fvector,
    pub cone: f32,
}

impl Default for ScriptLightState {
    fn default() -> Self {
        Self {
            enabled: true,
            light_type: 1,
            range: 10.0,
            shadow: false,
            lanim: String::new(),
            lanim_brightness: 1.0,
            volumetric: false,
            volumetric_quality: 1.0,
            volumetric_intensity: 0.5,
            volumetric_distance: 1.0,
            hud_mode: false,
            color: Fcolor {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            texture: String::new(),
            position: Fvector::default(),
            direction: Fvector::new(0.0, 0.0, 1.0),
            cone: 1.0,
        }
    }
}

/// Script-spawned glow sprite (`ScriptGlow`).
#[derive(Clone, Debug)]
pub struct ScriptGlowState {
    pub enabled: bool,
    pub range: f32,
    pub color: Fcolor,
    pub lanim: String,
    pub lanim_brightness: f32,
    pub texture: String,
    pub position: Fvector,
    pub direction: Fvector,
}

impl Default for ScriptGlowState {
    fn default() -> Self {
        Self {
            enabled: true,
            range: 2.0,
            color: Fcolor {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            },
            lanim: String::new(),
            lanim_brightness: 1.0,
            texture: String::new(),
            position: Fvector::default(),
            direction: Fvector::new(0.0, 0.0, 1.0),
        }
    }
}

/// Overridden environment value stored by `weather.set_value_*` / `boost_value`.
#[derive(Clone, Debug)]
pub enum WeatherVal {
    Num(f32),
    Vec(Fvector),
    Str(String),
}

// ---- Wrapper handle classes ----

#[derive(Clone)]
pub struct InventoryItemHandle(pub ObjectRef);
impl ScriptClass for InventoryItemHandle {}

macro_rules! item_subclass {
    ($name:ident) => {
        #[derive(Clone)]
        pub struct $name(pub InventoryItemHandle);
        impl ScriptClass for $name {
            fn base_ref(&self, wanted: TypeId) -> Option<&dyn Any> {
                (wanted == TypeId::of::<InventoryItemHandle>()).then_some(&self.0)
            }
            fn base_mut(&mut self, wanted: TypeId) -> Option<&mut dyn Any> {
                (wanted == TypeId::of::<InventoryItemHandle>()).then_some(&mut self.0)
            }
        }
    };
}

item_subclass!(WeaponHandle);
item_subclass!(CustomOutfitHandle);
item_subclass!(HelmetHandle);
item_subclass!(EatableItemHandle);
item_subclass!(WeaponAmmoHandle);

#[derive(Clone)]
pub struct InventoryOwnerHandle(pub ObjectRef);
impl ScriptClass for InventoryOwnerHandle {}

#[derive(Clone)]
pub struct ActorClassHandle(pub ObjectRef);
impl ScriptClass for ActorClassHandle {}

#[derive(Clone)]
pub struct ActorConditionHandle(pub ObjectRef);
impl ScriptClass for ActorConditionHandle {}

pub struct ScriptLight {
    id: u32,
    core: Option<Weak<Core>>,
    state: ScriptLightState,
}
impl ScriptClass for ScriptLight {}

impl Drop for ScriptLight {
    fn drop(&mut self) {
        if let Some(core) = self.core.as_ref().and_then(Weak::upgrade)
            && let Ok(mut map) = core.script_lights.try_borrow_mut()
        {
            map.remove(&self.id);
        }
    }
}

pub struct ScriptGlow {
    id: u32,
    core: Option<Weak<Core>>,
    state: ScriptGlowState,
}
impl ScriptClass for ScriptGlow {}

impl Drop for ScriptGlow {
    fn drop(&mut self) {
        if let Some(core) = self.core.as_ref().and_then(Weak::upgrade)
            && let Ok(mut map) = core.script_glows.try_borrow_mut()
        {
            map.remove(&self.id);
        }
    }
}

#[derive(Clone, Default)]
pub struct RayPick {
    pub pos: Fvector,
    pub dir: Fvector,
    pub range: f32,
    pub flags: i32,
    pub ignore_id: Option<u16>,
    pub hit_dist: f32,
    pub hit_obj: Option<ObjectRef>,
    pub hit_elem: i32,
    pub hit_normal: Fvector,
}
impl ScriptClass for RayPick {}

// Post-process `color`, `noise`, `duality`, `effector_params`, `effector`
// (used in Shadow of Chernobyl NPP `sr_aes_deadzone.script` and Anomaly).

#[derive(Clone, Copy, Default)]
pub struct PpColor {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}
impl ScriptClass for PpColor {}

#[derive(Clone, Copy, Default)]
pub struct PpNoise {
    pub intensity: f32,
    pub grain: f32,
    pub fps: f32,
}
impl ScriptClass for PpNoise {}

#[derive(Clone, Copy, Default)]
pub struct PpDuality {
    pub h: f32,
    pub v: f32,
}
impl ScriptClass for PpDuality {}

#[derive(Clone, Copy, Default)]
pub struct EffectorParams {
    pub color_base: PpColor,
    pub color_gray: PpColor,
    pub color_add: PpColor,
    pub gray: f32,
    pub blur: f32,
    pub dual: PpDuality,
    pub noise: PpNoise,
}
impl ScriptClass for EffectorParams {}

#[derive(Clone, Default)]
pub struct ScriptEffector {
    pub id: i32,
    pub timeout: f32,
    pub active: bool,
}
impl ScriptClass for ScriptEffector {}

// ---- Helpers ----

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

fn core_of(s: &Stack) -> Result<&Core, String> {
    s.core().ok_or_else(|| QUIET.to_string())
}

fn this_core(s: &Stack) -> Result<(&Core, ObjectRef), String> {
    Ok((core_of(s)?, this(s)?))
}

fn object_arg(s: &Stack, idx: i32) -> Option<ObjectRef> {
    s.with(idx, |h: &ObjectHandle| h.0.clone()).ok()
}

fn number(s: &mut Stack, v: f64) -> Result<i32, String> {
    s.push_number(v);
    Ok(1)
}

fn boolean(s: &mut Stack, v: bool) -> Result<i32, String> {
    s.push_bool(v);
    Ok(1)
}

fn nil(s: &mut Stack) -> Result<i32, String> {
    s.push(&Value::Nil);
    Ok(1)
}

fn item_obj(s: &Stack) -> Result<ObjectRef, String> {
    s.with(1, |h: &InventoryItemHandle| h.0.clone()).map_err(q)
}

fn ini_float(core: &Core, section: &str, key: &str, default: f32) -> f32 {
    core.system_ini()
        .borrow()
        .read_string(section, key)
        .map_or(default, |v| atof(v) as f32)
}

fn ini_int(core: &Core, section: &str, key: &str, default: i32) -> i32 {
    core.system_ini()
        .borrow()
        .read_string(section, key)
        .map_or(default, crate::server_objects::atoi)
}

fn item_kind_for(core: &Core, obj: &ObjectRef) -> ItemKind {
    let sec = obj
        .try_borrow()
        .map(|o| o.desc.section.clone())
        .unwrap_or_default();
    let cls = core
        .system_ini()
        .borrow()
        .read_string(&sec, "class")
        .unwrap_or("")
        .to_string();
    item_kind_of_class(&cls)
}

fn server_kind_for(core: &Core, id: u16) -> Option<Kind> {
    core.alife()
        .and_then(|a| a.object(id))
        .and_then(|so| so.try_borrow().ok().map(|s| s.kind))
}

fn compute_item_weight(core: &Core, obj: &ObjectRef) -> f32 {
    let (id, sec, ovr, rem_ovr, max_ovr) = match obj.try_borrow() {
        Ok(o) => (
            o.desc.id,
            o.desc.section.clone(),
            o.world.anomaly.weight_override,
            o.world.anomaly.remaining_uses,
            o.world.anomaly.max_uses,
        ),
        Err(_) => return 0.0,
    };
    if let Some(w) = ovr {
        return w;
    }
    if let Some(pi) = core.player_item(id) {
        return pi.borrow().weight();
    }
    let base = ini_float(core, &sec, "inv_weight", 0.0);
    let kind = item_kind_for(core, obj);
    if kind == ItemKind::Ammo {
        let box_sz = ini_int(core, &sec, "box_size", 1).max(1) as f32;
        let curr = core
            .alife()
            .and_then(|a| a.object(id))
            .map_or(box_sz, |so| f32::from(so.borrow().ammo_left));
        return base * (curr / box_sz);
    }
    if kind == ItemKind::Eatable {
        let max_u = max_ovr.unwrap_or_else(|| {
            ini_int(
                core,
                &sec,
                "max_uses",
                ini_int(core, &sec, "eat_portions_num", 1),
            )
            .max(1)
        });
        if max_u > 1 {
            let rem = rem_ovr.unwrap_or(max_u).clamp(0, max_u);
            return base * (rem as f32 / max_u as f32);
        }
    }
    base
}

fn compute_item_cost(core: &Core, obj: &ObjectRef) -> f32 {
    let (id, sec, ovr, rem_ovr, max_ovr) = match obj.try_borrow() {
        Ok(o) => (
            o.desc.id,
            o.desc.section.clone(),
            o.world.anomaly.cost_override,
            o.world.anomaly.remaining_uses,
            o.world.anomaly.max_uses,
        ),
        Err(_) => return 0.0,
    };
    if let Some(c) = ovr {
        return c;
    }
    if let Some(pi) = core.player_item(id) {
        return pi.borrow().cost();
    }
    let base = ini_float(core, &sec, "cost", 0.0);
    if item_kind_for(core, obj) == ItemKind::Eatable {
        let max_u = max_ovr.unwrap_or_else(|| {
            ini_int(
                core,
                &sec,
                "max_uses",
                ini_int(core, &sec, "eat_portions_num", 1),
            )
            .max(1)
        });
        if max_u > 1 {
            let rem = rem_ovr.unwrap_or(max_u).clamp(0, max_u);
            return base * (rem as f32 / max_u as f32);
        }
    }
    base
}

fn get_item_condition(core: &Core, obj: &ObjectRef) -> f32 {
    let Ok(o) = obj.try_borrow() else {
        return 1.0;
    };
    if let Some(pi) = core.player_item(o.desc.id) {
        return pi.borrow().condition;
    }
    core.alife()
        .and_then(|a| a.object(o.desc.id))
        .map_or(1.0, |so| so.borrow().condition)
}

fn set_item_condition(core: &Core, obj: &ObjectRef, val: f32) {
    let c = clamp_f32(val, 0.0, 1.0);
    let Ok(o) = obj.try_borrow() else {
        return;
    };
    let id = o.desc.id;
    drop(o);
    if let Some(so) = core.alife().and_then(|a| a.object(id)) {
        so.borrow_mut().condition = c;
    }
    if let Some(pi) = core.player_item(id) {
        pi.borrow_mut().condition = c;
    }
}

fn get_ammo_elapsed_val(core: &Core, obj: &ObjectRef) -> i32 {
    let Ok(o) = obj.try_borrow() else {
        return 0;
    };
    if let Some(pi) = core.player_item(o.desc.id) {
        return pi.borrow().ammo;
    }
    core.alife()
        .and_then(|a| a.object(o.desc.id))
        .map_or(0, |so| i32::from(so.borrow().ammo_elapsed))
}

fn set_ammo_elapsed_val(core: &Core, obj: &ObjectRef, count: i32) {
    let c = count.max(0);
    let Ok(o) = obj.try_borrow() else {
        return;
    };
    let id = o.desc.id;
    drop(o);
    if let Some(so) = core.alife().and_then(|a| a.object(id)) {
        so.borrow_mut().ammo_elapsed = c as u16;
    }
    if let Some(pi) = core.player_item(id) {
        pi.borrow_mut().ammo = c;
    }
}

fn get_ammo_type_val(core: &Core, obj: &ObjectRef) -> i32 {
    let Ok(o) = obj.try_borrow() else {
        return 0;
    };
    if let Some(pi) = core.player_item(o.desc.id) {
        return pi.borrow().ammo_type;
    }
    core.alife()
        .and_then(|a| a.object(o.desc.id))
        .map_or(0, |so| i32::from(so.borrow().ammo_type))
}

fn set_ammo_type_val(core: &Core, obj: &ObjectRef, ty: i32) {
    let t = ty.max(0);
    let Ok(o) = obj.try_borrow() else {
        return;
    };
    let id = o.desc.id;
    drop(o);
    if let Some(so) = core.alife().and_then(|a| a.object(id)) {
        so.borrow_mut().ammo_type = t as u8;
    }
    if let Some(pi) = core.player_item(id) {
        pi.borrow_mut().ammo_type = t;
    }
}

fn get_addon_flags_val(core: &Core, obj: &ObjectRef) -> u8 {
    let Ok(o) = obj.try_borrow() else {
        return 0;
    };
    if let Some(pi) = core.player_item(o.desc.id) {
        return pi.borrow().addons;
    }
    core.alife()
        .and_then(|a| a.object(o.desc.id))
        .map_or(0, |so| so.borrow().addon_flags)
}

fn set_addon_flags_val(core: &Core, obj: &ObjectRef, flags: u8) {
    let Ok(o) = obj.try_borrow() else {
        return;
    };
    let id = o.desc.id;
    drop(o);
    if let Some(so) = core.alife().and_then(|a| a.object(id)) {
        so.borrow_mut().addon_flags = flags;
    }
    if let Some(pi) = core.player_item(id) {
        pi.borrow_mut().addons = flags;
    }
}

fn get_max_uses_val(core: &Core, obj: &ObjectRef) -> i32 {
    let Ok(o) = obj.try_borrow() else {
        return 1;
    };
    if let Some(m) = o.world.anomaly.max_uses {
        return m.max(1);
    }
    let sec = o.desc.section.clone();
    drop(o);
    ini_int(
        core,
        &sec,
        "max_uses",
        ini_int(core, &sec, "eat_portions_num", 1),
    )
    .max(1)
}

fn get_remaining_uses_val(core: &Core, obj: &ObjectRef) -> i32 {
    let max_u = get_max_uses_val(core, obj);
    let Ok(o) = obj.try_borrow() else {
        return max_u;
    };
    if let Some(r) = o.world.anomaly.remaining_uses {
        return r.max(0);
    }
    if let Some(pi) = core.player_item(o.desc.id) {
        return pi.borrow().portions.max(0);
    }
    max_u
}

fn set_remaining_uses_val(core: &Core, obj: &ObjectRef, n: i32) {
    let clamped = n.max(0);
    let Ok(mut o) = obj.try_borrow_mut() else {
        return;
    };
    let id = o.desc.id;
    o.world.anomaly.remaining_uses = Some(clamped);
    drop(o);
    if let Some(pi) = core.player_item(id) {
        pi.borrow_mut().portions = clamped;
    }
}

const HIT_PROT_KEYS: [&str; 11] = [
    "burn_protection",
    "shock_protection",
    "strike_protection",
    "wound_protection",
    "radiation_protection",
    "telepatic_protection",
    "chemical_burn_protection",
    "explosion_protection",
    "fire_wound_protection",
    "fire_wound_protection",
    "telepatic_protection",
];

fn item_prop(core: &Core, obj: &ObjectRef, ltx_key: &str) -> f32 {
    let Ok(o) = obj.try_borrow() else {
        return 0.0;
    };
    if let Some(&v) = o.world.anomaly.prop_overrides.get(ltx_key) {
        return v;
    }
    let sec = o.desc.section.clone();
    drop(o);
    ini_float(core, &sec, ltx_key, 0.0)
}

fn set_item_prop(obj: &ObjectRef, ltx_key: &str, v: f32) {
    if let Ok(mut o) = obj.try_borrow_mut() {
        o.world
            .anomaly
            .prop_overrides
            .insert(ltx_key.to_string(), v);
    }
}

macro_rules! restore_prop {
    ($cls:expr_2021, $extract:expr_2021, $prop:literal, $key:literal) => {
        $cls.property(
            $prop,
            f!(|s| {
                let core = core_of(s)?;
                let o: ObjectRef = ($extract)(s)?;
                number(s, f64::from(item_prop(core, &o, $key)))
            }),
            Some(f!(|s| {
                let o: ObjectRef = ($extract)(s)?;
                set_item_prop(&o, $key, s.number_lenient(2) as f32);
                Ok(0)
            })),
        )
    };
}

fn artefact_obj(s: &Stack) -> Result<ObjectRef, String> {
    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)
}

/// Attaches `CInventoryItem` & restore-speed members onto `CArtefact`.
pub(crate) fn add_artefact_methods(
    cls: ClassBuilder<'_, ArtefactHandle>,
) -> ClassBuilder<'_, ArtefactHandle> {
    let cls = cls
        .function(
            "Weight",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?,
                );
                number(s, f64::from(compute_item_weight(c, &o)))
            }),
        )
        .function(
            "SetWeight",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.weight_override =
                    Some(s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "Cost",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?,
                );
                number(s, f64::from(compute_item_cost(c, &o)))
            }),
        )
        .function(
            "SetCost",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.cost_override =
                    Some(s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "GetCondition",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?,
                );
                number(s, f64::from(get_item_condition(c, &o)))
            }),
        )
        .function(
            "SetCondition",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?,
                );
                set_item_condition(c, &o, s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "AdditionalInventoryWeight",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?,
                );
                number(
                    s,
                    f64::from(item_prop(c, &o, "additional_inventory_weight")),
                )
            }),
        )
        .function(
            "SetAdditionalInventoryWeight",
            f!(|s| {
                let o = s.with(1, |h: &ArtefactHandle| h.0.clone()).map_err(q)?;
                set_item_prop(
                    &o,
                    "additional_inventory_weight",
                    s.number_lenient(2) as f32,
                );
                Ok(0)
            }),
        );
    let cls = restore_prop!(
        cls,
        artefact_obj,
        "m_fHealthRestoreSpeed",
        "health_restore_speed"
    );
    let cls = restore_prop!(
        cls,
        artefact_obj,
        "m_fRadiationRestoreSpeed",
        "radiation_restore_speed"
    );
    let cls = restore_prop!(
        cls,
        artefact_obj,
        "m_fSatietyRestoreSpeed",
        "satiety_restore_speed"
    );
    let cls = restore_prop!(
        cls,
        artefact_obj,
        "m_fPowerRestoreSpeed",
        "power_restore_speed"
    );
    restore_prop!(
        cls,
        artefact_obj,
        "m_fBleedingRestoreSpeed",
        "bleeding_restore_speed"
    )
}

// ---- Registration of Anomaly classes & namespaces ----

pub fn register_anomaly(lua: &mut Lua) -> Result<(), String> {
    register_item_classes(lua)?;
    register_owner_and_condition_classes(lua)?;
    register_lights_and_ray_pick(lua)?;
    register_postprocess_classes(lua)?;
    register_anomaly_namespaces(lua);
    Ok(())
}

fn register_item_classes(lua: &mut Lua) -> Result<(), String> {
    lua.class::<InventoryItemHandle>("CInventoryItem")
        .function(
            "Weight",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(compute_item_weight(c, &o)))
            }),
        )
        .function(
            "SetWeight",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.weight_override =
                    Some(s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "Cost",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(compute_item_cost(c, &o)))
            }),
        )
        .function(
            "SetCost",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.cost_override =
                    Some(s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "GetCondition",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(get_item_condition(c, &o)))
            }),
        )
        .function(
            "SetCondition",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                set_item_condition(c, &o, s.number_lenient(2) as f32);
                Ok(0)
            }),
        )
        .function(
            "CanTake",
            f!(|s| {
                let o = item_obj(s)?;
                boolean(s, o.try_borrow().map_err(q)?.world.anomaly.can_take)
            }),
        )
        .function(
            "SetCanTake",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.can_take = s.boolean(2);
                Ok(0)
            }),
        )
        .function(
            "CanTrade",
            f!(|s| {
                let o = item_obj(s)?;
                boolean(s, o.try_borrow().map_err(q)?.world.anomaly.can_trade)
            }),
        )
        .function(
            "SetCanTrade",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.can_trade = s.boolean(2);
                Ok(0)
            }),
        )
        .function("HandDependence", |s| number(s, 1.0))
        .function("ActivateItem", |s| boolean(s, true))
        .function("DeactivateItem", |_| Ok(0))
        .function(
            "has_upgrade",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let id = o.try_borrow().map_err(q)?.desc.id;
                let upg = s.string_lenient(2);
                let has = c
                    .alife()
                    .and_then(|a| a.object(id))
                    .is_some_and(|so| so.borrow().upgrades.contains(&upg));
                boolean(s, has)
            }),
        )
        .function(
            "install_upgrade",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let id = o.try_borrow().map_err(q)?.desc.id;
                let upg = s.string_lenient(2);
                if upg.is_empty() {
                    return boolean(s, false);
                }
                if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    let mut sb = so.borrow_mut();
                    if !sb.upgrades.contains(&upg) {
                        sb.upgrades.push(upg.clone());
                    }
                }
                if let Some(pi) = c.player_item(id) {
                    let mut pb = pi.borrow_mut();
                    if !pb.upgrades.contains(&upg) {
                        pb.upgrades.push(upg);
                    }
                }
                boolean(s, true)
            }),
        )
        .register()?;

    lua.class::<WeaponHandle>("CWeapon")
        .base::<InventoryItemHandle>()
        .function(
            "GetAmmoElapsed",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(get_ammo_elapsed_val(c, &o)))
            }),
        )
        .function(
            "SetAmmoElapsed",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                set_ammo_elapsed_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function(
            "GetAmmoMagSize",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let (sec, ovr) = {
                    let ob = o.try_borrow().map_err(q)?;
                    (ob.desc.section.clone(), ob.world.anomaly.mag_size_override)
                };
                let sz = ovr.unwrap_or_else(|| ini_int(c, &sec, "ammo_mag_size", 0));
                number(s, f64::from(sz))
            }),
        )
        .function(
            "SetAmmoMagSize",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .mag_size_override = Some(f64_to_i32(s.number_lenient(2)).max(0));
                Ok(0)
            }),
        )
        .function(
            "GetAmmoType",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(get_ammo_type_val(c, &o)))
            }),
        )
        .function(
            "SetAmmoType",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                set_ammo_type_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function(
            "GetState",
            f!(|s| {
                let o = item_obj(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.weapon_state),
                )
            }),
        )
        .function(
            "GetNextState",
            f!(|s| {
                let o = item_obj(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.weapon_state),
                )
            }),
        )
        .function(
            "SwitchState",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.weapon_state =
                    f64_to_i32(s.number_lenient(2));
                Ok(0)
            }),
        )
        .function(
            "IsMisfire",
            f!(|s| {
                let o = item_obj(s)?;
                boolean(s, o.try_borrow().map_err(q)?.world.anomaly.weapon_misfire)
            }),
        )
        .function(
            "SetMisfire",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.weapon_misfire = s.boolean(2);
                Ok(0)
            }),
        )
        .function("IsZoomed", |s| boolean(s, false))
        .function(
            "GetZoomFactor",
            f!(|s| {
                let o = item_obj(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.weapon_zoom_factor),
                )
            }),
        )
        .function(
            "SetZoomFactor",
            f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .weapon_zoom_factor = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "ScopeAttached",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                boolean(s, (get_addon_flags_val(c, &o) & 1) != 0)
            }),
        )
        .function(
            "GranadeLauncherAttached",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                boolean(s, (get_addon_flags_val(c, &o) & 2) != 0)
            }),
        )
        .function(
            "GrenadeLauncherAttached",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                boolean(s, (get_addon_flags_val(c, &o) & 2) != 0)
            }),
        )
        .function(
            "SilencerAttached",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                boolean(s, (get_addon_flags_val(c, &o) & 4) != 0)
            }),
        )
        .function(
            "GetFireDispersion",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(
                    s,
                    f64::from(ini_float(c, &sec, "fire_dispersion_base", 0.2)),
                )
            }),
        )
        .function(
            "GetBaseDispersion",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(
                    s,
                    f64::from(ini_float(c, &sec, "fire_dispersion_base", 0.2)),
                )
            }),
        )
        .function(
            "RPM",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(s, f64::from(ini_float(c, &sec, "rpm", 600.0)))
            }),
        )
        .function("Set_mOffset", |_| Ok(0))
        .function("Set_mStrapOffset", |_| Ok(0))
        .function("Set_mFirePoint", |_| Ok(0))
        .function("Set_mFirePoint2", |_| Ok(0))
        .function("Set_mShellPoint", |_| Ok(0))
        .register()?;

    let outfit = lua
        .class::<CustomOutfitHandle>("CCustomOutfit")
        .base::<InventoryItemHandle>()
        .property(
            "bIsHelmetAvaliable",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                let ok = c
                    .system_ini()
                    .borrow()
                    .read_string(&sec, "helmet_avaliable")
                    .is_none_or(Ini::is_bool);
                boolean(s, ok)
            }),
            Some(|_| Ok(0)),
        )
        .function(
            "GetDefHitTypeProtection",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let idx = f64_to_i32(s.number_lenient(2)).max(0) as usize;
                let key = HIT_PROT_KEYS
                    .get(idx)
                    .copied()
                    .unwrap_or("fire_wound_protection");
                let cond = get_item_condition(c, &o);
                number(s, f64::from(item_prop(c, &o, key) * cond))
            }),
        )
        .function("GetBoneArmor", |s| number(s, 0.2))
        .function(
            "HitThruArmour",
            f!(|s| number(s, s.number_lenient(2) * 0.5)),
        );
    let outfit = restore_prop!(outfit, item_obj, "m_fPowerLoss", "power_loss");
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_additional_weight",
        "additional_inventory_weight"
    );
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_additional_weight2",
        "additional_inventory_weight2"
    );
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_fHealthRestoreSpeed",
        "health_restore_speed"
    );
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_fRadiationRestoreSpeed",
        "radiation_restore_speed"
    );
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_fSatietyRestoreSpeed",
        "satiety_restore_speed"
    );
    let outfit = restore_prop!(
        outfit,
        item_obj,
        "m_fPowerRestoreSpeed",
        "power_restore_speed"
    );
    restore_prop!(
        outfit,
        item_obj,
        "m_fBleedingRestoreSpeed",
        "bleeding_restore_speed"
    )
    .register()?;

    let helmet = lua
        .class::<HelmetHandle>("CHelmet")
        .base::<InventoryItemHandle>()
        .function(
            "GetDefHitTypeProtection",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let idx = f64_to_i32(s.number_lenient(2)).max(0) as usize;
                let key = HIT_PROT_KEYS
                    .get(idx)
                    .copied()
                    .unwrap_or("fire_wound_protection");
                let cond = get_item_condition(c, &o);
                number(s, f64::from(item_prop(c, &o, key) * cond))
            }),
        )
        .function("GetBoneArmor", |s| number(s, 0.2))
        .function(
            "HitThruArmour",
            f!(|s| number(s, s.number_lenient(2) * 0.5)),
        );
    let helmet = restore_prop!(helmet, item_obj, "m_fPowerLoss", "power_loss");
    let helmet = restore_prop!(
        helmet,
        item_obj,
        "m_fHealthRestoreSpeed",
        "health_restore_speed"
    );
    let helmet = restore_prop!(
        helmet,
        item_obj,
        "m_fRadiationRestoreSpeed",
        "radiation_restore_speed"
    );
    let helmet = restore_prop!(
        helmet,
        item_obj,
        "m_fSatietyRestoreSpeed",
        "satiety_restore_speed"
    );
    let helmet = restore_prop!(
        helmet,
        item_obj,
        "m_fPowerRestoreSpeed",
        "power_restore_speed"
    );
    restore_prop!(
        helmet,
        item_obj,
        "m_fBleedingRestoreSpeed",
        "bleeding_restore_speed"
    )
    .register()?;

    lua.class::<EatableItemHandle>("CEatableItem")
        .base::<InventoryItemHandle>()
        .property(
            "m_bRemoveAfterUse",
            f!(|s| {
                let o = item_obj(s)?;
                boolean(s, o.try_borrow().map_err(q)?.world.anomaly.remove_after_use)
            }),
            Some(f!(|s| {
                let o = item_obj(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .remove_after_use = s.boolean(2);
                Ok(0)
            })),
        )
        .function(
            "Empty",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                boolean(s, get_remaining_uses_val(c, &o) <= 0)
            }),
        )
        .function(
            "GetMaxUses",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(get_max_uses_val(c, &o)))
            }),
        )
        .function(
            "GetRemainingUses",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                number(s, f64::from(get_remaining_uses_val(c, &o)))
            }),
        )
        .function(
            "SetRemainingUses",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                set_remaining_uses_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .register()?;

    lua.class::<WeaponAmmoHandle>("CWeaponAmmo")
        .base::<InventoryItemHandle>()
        .property(
            "m_boxSize",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(s, f64::from(ini_int(c, &sec, "box_size", 1).max(1)))
            }),
            Some(|_| Ok(0)),
        )
        .property(
            "m_boxCurr",
            f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let id = o.try_borrow().map_err(q)?.desc.id;
                let curr = if let Some(pi) = c.player_item(id) {
                    pi.borrow().ammo
                } else {
                    c.alife()
                        .and_then(|a| a.object(id))
                        .map_or(1, |so| i32::from(so.borrow().ammo_left))
                };
                number(s, f64::from(curr))
            }),
            Some(f!(|s| {
                let (c, o) = (core_of(s)?, item_obj(s)?);
                let id = o.try_borrow().map_err(q)?.desc.id;
                let v = f64_to_i32(s.number_lenient(2)).max(0);
                if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().ammo_left = v as u16;
                }
                if let Some(pi) = c.player_item(id) {
                    pi.borrow_mut().ammo = v;
                }
                Ok(0)
            })),
        )
        .property("m_4to1_tracer", |s| boolean(s, true), Some(|_| Ok(0)))
        .register()
}

fn register_owner_and_condition_classes(lua: &mut Lua) -> Result<(), String> {
    lua.class::<InventoryOwnerHandle>("CInventoryOwner")
        .function(
            "CharacterName",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let name = if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().name.clone()
                } else {
                    c.alife()
                        .and_then(|a| a.object(id))
                        .map_or_else(String::new, |so| so.borrow().trader.character_name.clone())
                };
                s.push(&Value::Str(name));
                Ok(1)
            }),
        )
        .function(
            "SetCharacterName",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let name = s.string_lenient(2);
                if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow_mut().name = name.clone();
                }
                if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().trader.character_name = name;
                }
                Ok(0)
            }),
        )
        .function(
            "IconName",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let icon = if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().icon.clone()
                } else {
                    c.alife()
                        .and_then(|a| a.object(id))
                        .map_or_else(String::new, |so| so.borrow().trader.character_icon.clone())
                };
                s.push(&Value::Str(icon));
                Ok(1)
            }),
        )
        .function(
            "SetIcon",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let icon = s.string_lenient(2);
                if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow_mut().icon = icon.clone();
                }
                if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().trader.character_icon = icon;
                }
                Ok(0)
            }),
        )
        .function(
            "total_weight",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let w = if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().inventory.total_weight()
                } else {
                    0.0
                };
                number(s, f64::from(w))
            }),
        )
        .function(
            "GetMoney",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let m = if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().money
                } else {
                    c.alife()
                        .and_then(|a| a.object(id))
                        .map_or(0, |so| so.borrow().trader.money as i32)
                };
                number(s, f64::from(m))
            }),
        )
        .function(
            "SetMoney",
            f!(|s| {
                let (c, o) = (
                    core_of(s)?,
                    s.with(1, |h: &InventoryOwnerHandle| h.0.clone())
                        .map_err(q)?,
                );
                let id = o.try_borrow().map_err(q)?.desc.id;
                let m = f64_to_i32(s.number_lenient(2)).max(0);
                if id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow_mut().money = m;
                } else if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().trader.money = m as u32;
                }
                Ok(0)
            }),
        )
        .function("IsTalking", |s| {
            let talking = s
                .core()
                .is_some_and(|c| c.has_game_ui() && c.game_ui().is_talk_shown());
            boolean(s, talking)
        })
        .register()?;

    lua.class::<ActorConditionHandle>("CActorCondition")
        .function(
            "GetHealth",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(1.0, |p| p.borrow().condition.health);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetHealth",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.health =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "ChangeHealth",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    let mut pb = p.borrow_mut();
                    pb.condition.health =
                        clamp_f32(pb.condition.health + s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetPower",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(1.0, |p| p.borrow().condition.power);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetPower",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.power =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetMaxPower",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(1.0, |p| p.borrow().condition.max_power);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetMaxPower",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.max_power =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetSatiety",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(1.0, |p| p.borrow().condition.satiety);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetSatiety",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.satiety =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetRadiation",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(0.0, |p| p.borrow().condition.radiation);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetRadiation",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.radiation =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetPsyHealth",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(1.0, |p| p.borrow().condition.psy_health);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetPsyHealth",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.psy_health =
                        clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "BleedingSpeed",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(0.0, |p| p.borrow().condition.bleeding);
                number(s, f64::from(v))
            }),
        )
        .function(
            "WoundIncarnation",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(0.001, |p| p.borrow().condition.wound_incarnation_v);
                number(s, f64::from(v))
            }),
        )
        .function(
            "GetMaxWeight",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(50.0, |p| p.borrow().inventory.max_weight);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetMaxWeight",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().inventory.max_weight = (s.number_lenient(2) as f32).max(0.0);
                }
                Ok(0)
            }),
        )
        .function(
            "GetWalkWeight",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(60.0, |p| p.borrow().condition.max_walk_weight);
                number(s, f64::from(v))
            }),
        )
        .function(
            "SetWalkWeight",
            f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.max_walk_weight =
                        (s.number_lenient(2) as f32).max(0.0);
                }
                Ok(0)
            }),
        )
        .property(
            "m_MaxWalkWeight",
            f!(|s| {
                let v = core_of(s)?
                    .game_actor()
                    .map_or(60.0, |p| p.borrow().condition.max_walk_weight);
                number(s, f64::from(v))
            }),
            Some(f!(|s| {
                if let Some(p) = core_of(s)?.game_actor() {
                    p.borrow_mut().condition.max_walk_weight =
                        (s.number_lenient(2) as f32).max(0.0);
                }
                Ok(0)
            })),
        )
        .register()?;

    lua.class::<ActorClassHandle>("CActor")
        .function(
            "conditions",
            f!(|s| {
                let o = s.with(1, |h: &ActorClassHandle| h.0.clone()).map_err(q)?;
                s.push_object(ActorConditionHandle(o))?;
                Ok(1)
            }),
        )
        .register()
}

fn register_lights_and_ray_pick(lua: &mut Lua) -> Result<(), String> {
    lua.class::<ScriptLight>("ScriptLight")
        .constructor(|s| {
            let mut id = 1u32;
            let mut weak = None;
            let state = ScriptLightState::default();
            if let Some(core) = s.core() {
                id = core.next_light_id.get();
                core.next_light_id.set(id.wrapping_add(1));
                core.script_lights.borrow_mut().insert(id, state.clone());
                weak = Some(core.weak());
            }
            Ok(ScriptLight {
                id,
                core: weak,
                state,
            })
        })
        .property(
            "enabled",
            |s| boolean(s, s.with(1, |l: &ScriptLight| l.state.enabled)?),
            Some(|s| {
                let v = s.boolean(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.enabled = v)?;
                Ok(0)
            }),
        )
        .property(
            "type",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |l: &ScriptLight| l.state.light_type)?),
                )
            },
            Some(|s| {
                let v = f64_to_i32(s.number_lenient(2));
                s.with_mut(1, |l: &mut ScriptLight| l.state.light_type = v)?;
                Ok(0)
            }),
        )
        .property(
            "range",
            |s| number(s, f64::from(s.with(1, |l: &ScriptLight| l.state.range)?)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |l: &mut ScriptLight| l.state.range = v)?;
                Ok(0)
            }),
        )
        .property(
            "shadow",
            |s| boolean(s, s.with(1, |l: &ScriptLight| l.state.shadow)?),
            Some(|s| {
                let v = s.boolean(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.shadow = v)?;
                Ok(0)
            }),
        )
        .property(
            "lanim",
            |s| {
                let v = s.with(1, |l: &ScriptLight| l.state.lanim.clone())?;
                s.push(&Value::Str(v));
                Ok(1)
            },
            Some(|s| {
                let v = s.string_lenient(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.lanim = v)?;
                Ok(0)
            }),
        )
        .property(
            "lanim_brightness",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |l: &ScriptLight| l.state.lanim_brightness)?),
                )
            },
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |l: &mut ScriptLight| l.state.lanim_brightness = v)?;
                Ok(0)
            }),
        )
        .property(
            "volumetric",
            |s| boolean(s, s.with(1, |l: &ScriptLight| l.state.volumetric)?),
            Some(|s| {
                let v = s.boolean(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.volumetric = v)?;
                Ok(0)
            }),
        )
        .property(
            "volumetric_quality",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |l: &ScriptLight| l.state.volumetric_quality)?),
                )
            },
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |l: &mut ScriptLight| l.state.volumetric_quality = v)?;
                Ok(0)
            }),
        )
        .property(
            "volumetric_intensity",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |l: &ScriptLight| l.state.volumetric_intensity)?),
                )
            },
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |l: &mut ScriptLight| l.state.volumetric_intensity = v)?;
                Ok(0)
            }),
        )
        .property(
            "volumetric_distance",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |l: &ScriptLight| l.state.volumetric_distance)?),
                )
            },
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |l: &mut ScriptLight| l.state.volumetric_distance = v)?;
                Ok(0)
            }),
        )
        .property(
            "hud_mode",
            |s| boolean(s, s.with(1, |l: &ScriptLight| l.state.hud_mode)?),
            Some(|s| {
                let v = s.boolean(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.hud_mode = v)?;
                Ok(0)
            }),
        )
        .property(
            "color",
            |s| {
                let c = s.with(1, |l: &ScriptLight| l.state.color)?;
                s.push_object(c)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(c) = s.get::<Fcolor>(2) {
                    let _ = s.with_mut(1, |l: &mut ScriptLight| l.state.color = c);
                }
                Ok(0)
            }),
        )
        .property(
            "texture",
            |s| {
                let v = s.with(1, |l: &ScriptLight| l.state.texture.clone())?;
                s.push(&Value::Str(v));
                Ok(1)
            },
            Some(|s| {
                let v = s.string_lenient(2);
                s.with_mut(1, |l: &mut ScriptLight| l.state.texture = v)?;
                Ok(0)
            }),
        )
        .method("set_position", |this, s| {
            if let Ok(p) = s.get::<Fvector>(2) {
                this.state.position = p;
            }
            Ok(0)
        })
        .method("set_direction", |this, s| {
            if let Ok(d) = s.get::<Fvector>(2) {
                this.state.direction = d;
            }
            Ok(0)
        })
        .method("set_cone", |this, s| {
            this.state.cone = s.number_lenient(2) as f32;
            Ok(0)
        })
        .method("update", |this, s| {
            if let Some(core) = s.core() {
                core.script_lights
                    .borrow_mut()
                    .insert(this.id, this.state.clone());
            }
            Ok(0)
        })
        .register()?;

    lua.class::<ScriptGlow>("ScriptGlow")
        .constructor(|s| {
            let mut id = 1u32;
            let mut weak = None;
            let state = ScriptGlowState::default();
            if let Some(core) = s.core() {
                id = core.next_light_id.get();
                core.next_light_id.set(id.wrapping_add(1));
                core.script_glows.borrow_mut().insert(id, state.clone());
                weak = Some(core.weak());
            }
            Ok(ScriptGlow {
                id,
                core: weak,
                state,
            })
        })
        .property(
            "enabled",
            |s| boolean(s, s.with(1, |g: &ScriptGlow| g.state.enabled)?),
            Some(|s| {
                let v = s.boolean(2);
                s.with_mut(1, |g: &mut ScriptGlow| g.state.enabled = v)?;
                Ok(0)
            }),
        )
        .property(
            "range",
            |s| number(s, f64::from(s.with(1, |g: &ScriptGlow| g.state.range)?)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |g: &mut ScriptGlow| g.state.range = v)?;
                Ok(0)
            }),
        )
        .property(
            "color",
            |s| {
                let c = s.with(1, |g: &ScriptGlow| g.state.color)?;
                s.push_object(c)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(c) = s.get::<Fcolor>(2) {
                    let _ = s.with_mut(1, |g: &mut ScriptGlow| g.state.color = c);
                }
                Ok(0)
            }),
        )
        .property(
            "lanim",
            |s| {
                let v = s.with(1, |g: &ScriptGlow| g.state.lanim.clone())?;
                s.push(&Value::Str(v));
                Ok(1)
            },
            Some(|s| {
                let v = s.string_lenient(2);
                s.with_mut(1, |g: &mut ScriptGlow| g.state.lanim = v)?;
                Ok(0)
            }),
        )
        .property(
            "lanim_brightness",
            |s| {
                number(
                    s,
                    f64::from(s.with(1, |g: &ScriptGlow| g.state.lanim_brightness)?),
                )
            },
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |g: &mut ScriptGlow| g.state.lanim_brightness = v)?;
                Ok(0)
            }),
        )
        .property(
            "texture",
            |s| {
                let v = s.with(1, |g: &ScriptGlow| g.state.texture.clone())?;
                s.push(&Value::Str(v));
                Ok(1)
            },
            Some(|s| {
                let v = s.string_lenient(2);
                s.with_mut(1, |g: &mut ScriptGlow| g.state.texture = v)?;
                Ok(0)
            }),
        )
        .method("set_position", |this, s| {
            if let Ok(p) = s.get::<Fvector>(2) {
                this.state.position = p;
            }
            Ok(0)
        })
        .method("set_direction", |this, s| {
            if let Ok(d) = s.get::<Fvector>(2) {
                this.state.direction = d;
            }
            Ok(0)
        })
        .register()?;

    lua.class::<RayPick>("ray_pick")
        .constructor(|s| {
            let mut rp = RayPick {
                dir: Fvector::new(0.0, 0.0, 1.0),
                range: 100.0,
                hit_dist: 100.0,
                hit_elem: -1,
                hit_normal: Fvector::new(0.0, 1.0, 0.0),
                ..RayPick::default()
            };
            if s.top() >= 2
                && let Ok(p) = s.get::<Fvector>(2)
            {
                rp.pos = p;
            }
            if s.top() >= 3
                && let Ok(d) = s.get::<Fvector>(3)
            {
                rp.dir = d;
            }
            if s.top() >= 4 {
                rp.range = s.number_lenient(4) as f32;
                rp.hit_dist = rp.range;
            }
            if s.top() >= 5 {
                rp.flags = f64_to_i32(s.number_lenient(5));
            }
            if s.top() >= 6 {
                rp.ignore_id =
                    object_arg(s, 6).and_then(|o| o.try_borrow().ok().map(|b| b.desc.id));
            }
            Ok(rp)
        })
        .method("set_position", |this, s| {
            if let Ok(p) = s.get::<Fvector>(2) {
                this.pos = p;
            }
            Ok(0)
        })
        .method("set_direction", |this, s| {
            if let Ok(d) = s.get::<Fvector>(2) {
                this.dir = d;
            }
            Ok(0)
        })
        .method("set_range", |this, s| {
            this.range = s.number_lenient(2) as f32;
            Ok(0)
        })
        .method("set_flags", |this, s| {
            this.flags = f64_to_i32(s.number_lenient(2));
            Ok(0)
        })
        .method("set_ignore_object", |this, s| {
            this.ignore_id = object_arg(s, 2).and_then(|o| o.try_borrow().ok().map(|b| b.desc.id));
            Ok(0)
        })
        .method("query", |this, s| {
            let hit = run_ray_pick(this, s.core());
            boolean(s, hit)
        })
        .method("get_distance", |this, s| {
            number(s, f64::from(this.hit_dist))
        })
        .method("get_element", |this, s| number(s, f64::from(this.hit_elem)))
        .method("get_normal", |this, s| {
            s.push_object(this.hit_normal)?;
            Ok(1)
        })
        .method("get_object", |this, s| match &this.hit_obj {
            Some(o) => {
                s.push_object(ObjectHandle(o.clone()))?;
                Ok(1)
            }
            None => nil(s),
        })
        .register()
}

fn run_ray_pick(rp: &mut RayPick, core: Option<&Core>) -> bool {
    rp.hit_dist = rp.range;
    rp.hit_obj = None;
    rp.hit_elem = -1;
    let Some(core) = core else {
        return false;
    };
    let dir = rp.dir.normalize_safe();
    if dir.square_magnitude() < 1e-6 {
        return false;
    }
    let mut best_t = rp.range.max(0.0);
    let mut found: Option<ObjectRef> = None;
    let objs: Vec<ObjectRef> = core.objects.borrow().values().cloned().collect();
    for obj in objs {
        let Ok(o) = obj.try_borrow() else {
            continue;
        };
        if rp.ignore_id == Some(o.desc.id) {
            continue;
        }
        let center = Fvector::new(
            o.desc.position[0],
            o.desc.position[1] + 0.9,
            o.desc.position[2],
        );
        drop(o);
        let to_c = Fvector::new(
            center.x - rp.pos.x,
            center.y - rp.pos.y,
            center.z - rp.pos.z,
        );
        let proj = to_c.dotproduct(dir);
        if proj <= 0.0 || proj > best_t {
            continue;
        }
        let perp_sq = (to_c.square_magnitude() - proj * proj).max(0.0);
        if perp_sq <= 0.64 {
            best_t = proj;
            found = Some(obj);
        }
    }
    if let Some(obj) = found {
        rp.hit_dist = best_t;
        rp.hit_obj = Some(obj);
        rp.hit_elem = 0;
        rp.hit_normal = Fvector::new(-dir.x, -dir.y, -dir.z);
        true
    } else {
        false
    }
}

fn register_postprocess_classes(lua: &mut Lua) -> Result<(), String> {
    lua.class::<PpColor>("color")
        .constructor(|s| {
            if s.top() >= 4 {
                Ok(PpColor {
                    r: s.number_lenient(2) as f32,
                    g: s.number_lenient(3) as f32,
                    b: s.number_lenient(4) as f32,
                })
            } else {
                Ok(PpColor::default())
            }
        })
        .property(
            "r",
            |s| number(s, f64::from(s.get::<PpColor>(1)?.r)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |c: &mut PpColor| c.r = v)?;
                Ok(0)
            }),
        )
        .property(
            "g",
            |s| number(s, f64::from(s.get::<PpColor>(1)?.g)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |c: &mut PpColor| c.g = v)?;
                Ok(0)
            }),
        )
        .property(
            "b",
            |s| number(s, f64::from(s.get::<PpColor>(1)?.b)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |c: &mut PpColor| c.b = v)?;
                Ok(0)
            }),
        )
        .method("set", |this, s| {
            this.r = s.number_lenient(2) as f32;
            this.g = s.number_lenient(3) as f32;
            this.b = s.number_lenient(4) as f32;
            Ok(0)
        })
        .register()?;

    lua.class::<PpNoise>("noise")
        .constructor(|s| {
            if s.top() >= 4 {
                Ok(PpNoise {
                    intensity: s.number_lenient(2) as f32,
                    grain: s.number_lenient(3) as f32,
                    fps: s.number_lenient(4) as f32,
                })
            } else {
                Ok(PpNoise::default())
            }
        })
        .property(
            "intensity",
            |s| number(s, f64::from(s.get::<PpNoise>(1)?.intensity)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |n: &mut PpNoise| n.intensity = v)?;
                Ok(0)
            }),
        )
        .property(
            "grain",
            |s| number(s, f64::from(s.get::<PpNoise>(1)?.grain)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |n: &mut PpNoise| n.grain = v)?;
                Ok(0)
            }),
        )
        .property(
            "fps",
            |s| number(s, f64::from(s.get::<PpNoise>(1)?.fps)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |n: &mut PpNoise| n.fps = v)?;
                Ok(0)
            }),
        )
        .method("set", |this, s| {
            this.intensity = s.number_lenient(2) as f32;
            this.grain = s.number_lenient(3) as f32;
            this.fps = s.number_lenient(4) as f32;
            Ok(0)
        })
        .register()?;

    lua.class::<PpDuality>("duality")
        .constructor(|s| {
            if s.top() >= 3 {
                Ok(PpDuality {
                    h: s.number_lenient(2) as f32,
                    v: s.number_lenient(3) as f32,
                })
            } else {
                Ok(PpDuality::default())
            }
        })
        .property(
            "h",
            |s| number(s, f64::from(s.get::<PpDuality>(1)?.h)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |d: &mut PpDuality| d.h = v)?;
                Ok(0)
            }),
        )
        .property(
            "v",
            |s| number(s, f64::from(s.get::<PpDuality>(1)?.v)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |d: &mut PpDuality| d.v = v)?;
                Ok(0)
            }),
        )
        .method("set", |this, s| {
            this.h = s.number_lenient(2) as f32;
            this.v = s.number_lenient(3) as f32;
            Ok(0)
        })
        .register()?;

    lua.class::<EffectorParams>("effector_params")
        .constructor(|_| Ok(EffectorParams::default()))
        .property(
            "color_base",
            |s| {
                let c = s.get::<EffectorParams>(1)?.color_base;
                s.push_object(c)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(c) = s.get::<PpColor>(2) {
                    s.with_mut(1, |p: &mut EffectorParams| p.color_base = c)?;
                }
                Ok(0)
            }),
        )
        .property(
            "color_gray",
            |s| {
                let c = s.get::<EffectorParams>(1)?.color_gray;
                s.push_object(c)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(c) = s.get::<PpColor>(2) {
                    s.with_mut(1, |p: &mut EffectorParams| p.color_gray = c)?;
                }
                Ok(0)
            }),
        )
        .property(
            "color_add",
            |s| {
                let c = s.get::<EffectorParams>(1)?.color_add;
                s.push_object(c)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(c) = s.get::<PpColor>(2) {
                    s.with_mut(1, |p: &mut EffectorParams| p.color_add = c)?;
                }
                Ok(0)
            }),
        )
        .property(
            "gray",
            |s| number(s, f64::from(s.get::<EffectorParams>(1)?.gray)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |p: &mut EffectorParams| p.gray = v)?;
                Ok(0)
            }),
        )
        .property(
            "blur",
            |s| number(s, f64::from(s.get::<EffectorParams>(1)?.blur)),
            Some(|s| {
                let v = s.number_lenient(2) as f32;
                s.with_mut(1, |p: &mut EffectorParams| p.blur = v)?;
                Ok(0)
            }),
        )
        .property(
            "dual",
            |s| {
                let d = s.get::<EffectorParams>(1)?.dual;
                s.push_object(d)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(d) = s.get::<PpDuality>(2) {
                    s.with_mut(1, |p: &mut EffectorParams| p.dual = d)?;
                }
                Ok(0)
            }),
        )
        .property(
            "noise",
            |s| {
                let n = s.get::<EffectorParams>(1)?.noise;
                s.push_object(n)?;
                Ok(1)
            },
            Some(|s| {
                if let Ok(n) = s.get::<PpNoise>(2) {
                    s.with_mut(1, |p: &mut EffectorParams| p.noise = n)?;
                }
                Ok(0)
            }),
        )
        .method("assign", |this, s| {
            if let Ok(other) = s.get::<EffectorParams>(2) {
                *this = other;
            }
            Ok(0)
        })
        .register()?;

    lua.class::<ScriptEffector>("effector")
        .constructor(|s| {
            Ok(ScriptEffector {
                id: f64_to_i32(s.number_lenient(2)),
                timeout: s.number_lenient(3) as f32,
                active: false,
            })
        })
        .method("start", |this, _| {
            this.active = true;
            Ok(0)
        })
        .method("finish", |this, _| {
            this.active = false;
            Ok(0)
        })
        .virtual_function("process", |s| boolean(s, true))
        .register()
}

fn register_anomaly_namespaces(lua: &mut Lua) {
    lua.register("main_hud_shown", |s| {
        let shown = s
            .core()
            .is_some_and(|c| c.hud_visible.get() && !c.host().is_paused());
        boolean(s, shown)
    });

    // ---- `weather.*` ----
    namespace_function(lua, "weather", "pause", |s| {
        if let Some(c) = s.core() {
            c.weather_paused.set(s.boolean(1));
        }
        Ok(0)
    });
    namespace_function(lua, "weather", "is_paused", |s| {
        let p = s.core().is_some_and(|c| c.weather_paused.get());
        boolean(s, p)
    });
    for getter in ["get_value_numric", "get_value_numeric"] {
        namespace_function(lua, "weather", getter, |s| {
            let key = s.string_lenient(1);
            let v = s
                .core()
                .and_then(|c| match c.weather_overrides.borrow().get(&key) {
                    Some(WeatherVal::Num(n)) => Some(*n),
                    _ if key == "rain_density" => Some(c.host().rain_factor()),
                    _ => None,
                })
                .unwrap_or(0.0);
            number(s, f64::from(v))
        });
    }
    for setter in ["set_value_numric", "set_value_numeric"] {
        namespace_function(lua, "weather", setter, |s| {
            if let Some(c) = s.core() {
                let key = s.string_lenient(1);
                let val = s.number_lenient(2) as f32;
                c.weather_overrides
                    .borrow_mut()
                    .insert(key, WeatherVal::Num(val));
            }
            Ok(0)
        });
    }
    namespace_function(lua, "weather", "get_value_vector", |s| {
        let key = s.string_lenient(1);
        let v = s
            .core()
            .and_then(|c| match c.weather_overrides.borrow().get(&key) {
                Some(WeatherVal::Vec(v)) => Some(*v),
                _ => None,
            })
            .unwrap_or_default();
        s.push_object(v)?;
        Ok(1)
    });
    namespace_function(lua, "weather", "set_value_vector", |s| {
        if let Some(c) = s.core() {
            let key = s.string_lenient(1);
            let v = if let Ok(vec) = s.get::<Fvector>(2) {
                vec
            } else {
                Fvector::new(
                    s.number_lenient(2) as f32,
                    s.number_lenient(3) as f32,
                    s.number_lenient(4) as f32,
                )
            };
            c.weather_overrides
                .borrow_mut()
                .insert(key, WeatherVal::Vec(v));
        }
        Ok(0)
    });
    namespace_function(lua, "weather", "get_value_string", |s| {
        let key = s.string_lenient(1);
        let v = s
            .core()
            .and_then(|c| match c.weather_overrides.borrow().get(&key) {
                Some(WeatherVal::Str(st)) => Some(st.clone()),
                _ => None,
            })
            .unwrap_or_default();
        s.push(&Value::Str(v));
        Ok(1)
    });
    namespace_function(lua, "weather", "set_value_string", |s| {
        if let Some(c) = s.core() {
            c.weather_overrides
                .borrow_mut()
                .insert(s.string_lenient(1), WeatherVal::Str(s.string_lenient(2)));
        }
        Ok(0)
    });
    namespace_function(lua, "weather", "boost_value", |s| {
        if let Some(c) = s.core() {
            let key = s.string_lenient(1);
            let add = s.number_lenient(2) as f32;
            let mut map = c.weather_overrides.borrow_mut();
            let prev = match map.get(&key) {
                Some(WeatherVal::Num(n)) => *n,
                _ => 0.0,
            };
            map.insert(key, WeatherVal::Num(prev + add));
        }
        Ok(0)
    });
    namespace_function(lua, "weather", "boost_reset", |s| {
        if let Some(c) = s.core() {
            c.weather_overrides.borrow_mut().clear();
        }
        Ok(0)
    });

    // ---- `hud_adjust.*` ----
    namespace_function(lua, "hud_adjust", "enabled", |s| {
        let Some(c) = s.core() else {
            return boolean(s, false);
        };
        if s.top() >= 1 && matches!(s.value(1), Value::Bool(_)) {
            c.hud_adjust_enabled.set(s.boolean(1));
        }
        boolean(s, c.hud_adjust_enabled.get())
    });
    for stub in ["set_vector", "set_value", "remove_hud_model", "save"] {
        namespace_function(lua, "hud_adjust", stub, |_| Ok(0));
    }

    // ---- `game.*` ----
    namespace_function(lua, "game", "play_hud_motion", |s| {
        let sec = s.string_lenient(2);
        let anm = s.string_lenient(3);
        let spd = if s.top() >= 5 {
            s.number_lenient(5) as f32
        } else {
            1.0
        };
        let dur = s
            .core()
            .map_or(500, |c| c.host().play_hud_motion(&sec, &anm, spd));
        number(s, f64::from(dur))
    });
    namespace_function(lua, "game", "stop_hud_motion", |_| Ok(0));
    namespace_function(lua, "game", "play_hud_anm", |s| {
        let spd = if s.top() >= 3 {
            (s.number_lenient(3) as f32).max(0.1)
        } else {
            1.0
        };
        number(s, f64::from((500.0 / spd).round()))
    });
    namespace_function(lua, "game", "stop_hud_anm", |_| Ok(0));
    namespace_function(lua, "game", "stop_all_hud_anms", |_| Ok(0));
    namespace_function(lua, "game", "set_hud_anm_time", |_| Ok(0));
    namespace_function(lua, "game", "get_motion_length", |s| {
        let spd = if s.top() >= 3 {
            (s.number_lenient(3) as f32).max(0.1)
        } else {
            1.0
        };
        number(s, f64::from((500.0 / spd).round()))
    });
    namespace_function(lua, "game", "hud_motion_allowed", |s| {
        let allowed = s
            .core()
            .is_some_and(|c| c.hud_visible.get() && c.weapon_blocks.get() <= 0);
        boolean(s, allowed)
    });
    namespace_function(lua, "game", "world2ui", |s| {
        let Ok(pos) = s.get::<Fvector>(1) else {
            s.push_object(Fvector2 {
                x: -9999.0,
                y: -9999.0,
            })?;
            return Ok(1);
        };
        let frame = s.core().map_or_else(Default::default, |c| c.host().frame());
        let rel = Fvector::new(
            pos.x - frame.camera_position[0],
            pos.y - frame.camera_position[1],
            pos.z - frame.camera_position[2],
        );
        let right = Fvector::new(
            frame.camera_right[0],
            frame.camera_right[1],
            frame.camera_right[2],
        );
        let top = Fvector::new(
            frame.camera_top[0],
            frame.camera_top[1],
            frame.camera_top[2],
        );
        let fwd = Fvector::new(
            frame.camera_direction[0],
            frame.camera_direction[1],
            frame.camera_direction[2],
        );
        let z_cam = rel.dotproduct(fwd);
        if z_cam <= 0.001 {
            s.push_object(Fvector2 {
                x: -9999.0,
                y: -9999.0,
            })?;
            return Ok(1);
        }
        let half_fov_rad = (frame.fov.clamp(10.0, 160.0) * 0.5).to_radians();
        let tan_half_y = half_fov_rad.tan().max(1e-4);
        let aspect = (frame.width.max(1) as f32) / (frame.height.max(1) as f32);
        let tan_half_x = (tan_half_y * aspect).max(1e-4);
        let ndc_x = (rel.dotproduct(right) / z_cam) / tan_half_x;
        let ndc_y = (rel.dotproduct(top) / z_cam) / tan_half_y;
        let ui_x = (ndc_x * 0.5 + 0.5) * 1024.0;
        let ui_y = (0.5 - ndc_y * 0.5) * 768.0;
        s.push_object(Fvector2 { x: ui_x, y: ui_y })?;
        Ok(1)
    });
    namespace_function(lua, "game", "actor_weapon_lowered", |s| {
        let low = s.core().is_some_and(|c| c.weapon_lowered.get());
        boolean(s, low)
    });
    namespace_function(lua, "game", "lower_weapon", |s| {
        if let Some(c) = s.core() {
            let v = if s.top() >= 1 {
                s.boolean(1)
            } else {
                !c.weapon_lowered.get()
            };
            c.weapon_lowered.set(v);
        }
        Ok(0)
    });
    namespace_function(lua, "game", "get_actor_max_weight", |s| {
        let w = s
            .core()
            .and_then(|c| c.game_actor())
            .map_or(50.0, |p| p.borrow().inventory.max_weight);
        number(s, f64::from(w))
    });
    namespace_function(lua, "game", "get_actor_max_walk_weight", |s| {
        let w = s
            .core()
            .and_then(|c| c.game_actor())
            .map_or(60.0, |p| p.borrow().condition.max_walk_weight);
        number(s, f64::from(w))
    });

    // ---- `level.*` ----
    namespace_function(lua, "level", "get_target_obj", |s| {
        let obj = s.core().and_then(|c| {
            let q = c.host().target_ray_query();
            q.target_id.and_then(|id| c.find_object(id))
        });
        match obj {
            Some(o) => {
                s.push_object(ObjectHandle(o))?;
                Ok(1)
            }
            None => nil(s),
        }
    });
    namespace_function(lua, "level", "get_target_dist", |s| {
        let d = s
            .core()
            .map_or(100.0, |c| c.host().target_ray_query().distance);
        number(s, f64::from(d))
    });
    namespace_function(lua, "level", "get_target_element", |s| {
        let el = s.core().map_or(-1, |c| c.host().target_ray_query().element);
        number(s, f64::from(el))
    });
    namespace_function(lua, "level", "get_target_pos", |s| {
        let p = s
            .core()
            .map_or([0.0; 3], |c| c.host().target_ray_query().position);
        s.push_object(Fvector::new(p[0], p[1], p[2]))?;
        Ok(1)
    });
    namespace_function(lua, "level", "iterate_nearest", |s| {
        let Some(core) = s.core() else {
            return Ok(0);
        };
        let Ok(origin) = s.get::<Fvector>(1) else {
            return Ok(0);
        };
        let radius = s.number_lenient(2) as f32;
        let r_sq = radius.max(0.0) * radius.max(0.0);
        let l = s.l;
        // SAFETY: verify arg 3 is a Lua function before snapshotting objects.
        if unsafe { s.top() < 3 || !lua_isfunction(l, 3) } {
            return Ok(0);
        }
        // Snapshot matching `ObjectRef`s and drop `core.objects` borrow BEFORE calling Lua!
        let matches: Vec<ObjectRef> = core
            .objects
            .borrow()
            .values()
            .filter(|obj| {
                obj.try_borrow()
                    .is_ok_and(|o| o.position().distance_to_sqr(origin) <= r_sq)
            })
            .cloned()
            .collect();
        for obj in matches {
            // SAFETY: `l` is live; invoking `callback(game_object)` under traceback.
            unsafe {
                let top = lua_gettop(l);
                lua_pushcclosure(l, crate::engine::traceback, 0);
                lua_pushvalue(l, 3);
                s.push_object(ObjectHandle(obj))?;
                if lua_pcall(l, 1, 1, top + 1) != 0 {
                    lua_settop(l, top);
                    return Err(crate::state::SCRIPT_ERROR.to_string());
                }
                let stop = lua_toboolean(l, -1) != 0;
                lua_settop(l, top);
                if stop {
                    break;
                }
            }
        }
        Ok(0)
    });
    for action_fn in ["press_action", "release_action", "hold_action"] {
        namespace_function(lua, "level", action_fn, |_| Ok(0));
    }
    namespace_function(lua, "level", "block_action", |s| {
        if let Some(c) = s.core() {
            let bit = f64_to_u32(s.number_lenient(1)).min(63);
            c.blocked_actions
                .set(c.blocked_actions.get() | (1u64 << bit));
        }
        Ok(0)
    });
    namespace_function(lua, "level", "unblock_action", |s| {
        if let Some(c) = s.core() {
            let bit = f64_to_u32(s.number_lenient(1)).min(63);
            c.blocked_actions
                .set(c.blocked_actions.get() & !(1u64 << bit));
        }
        Ok(0)
    });
    namespace_function(lua, "level", "get_active_cam", |s| {
        let cam = s.core().map_or(0, |c| c.active_cam.get());
        number(s, f64::from(cam))
    });
    namespace_function(lua, "level", "set_active_cam", |s| {
        if let Some(c) = s.core() {
            c.active_cam
                .set(f64_to_i32(s.number_lenient(1)).clamp(0, 2));
        }
        Ok(0)
    });
    namespace_function(lua, "level", "ray_pick", |s| {
        let pos = s.get::<Fvector>(1).unwrap_or_default();
        let dir = s.get::<Fvector>(2).unwrap_or(Fvector::new(0.0, 0.0, 1.0));
        let range = s.number_lenient(3) as f32;
        let flags = f64_to_i32(s.number_lenient(4));
        let ignore_id = object_arg(s, 5).and_then(|o| o.try_borrow().ok().map(|b| b.desc.id));
        let mut rp = RayPick {
            pos,
            dir,
            range,
            flags,
            ignore_id,
            hit_dist: range,
            hit_obj: None,
            hit_elem: -1,
            hit_normal: Fvector::new(0.0, 1.0, 0.0),
        };
        let _ = run_ray_pick(&mut rp, s.core());
        s.push_object(rp)?;
        Ok(1)
    });
}

// ---- `game_object` extensions (`add_game_object`) ----

fn iterate_item_list(s: &mut Stack, items: Vec<u16>) -> Result<i32, String> {
    let owner = this(s)?;
    let core = core_of(s)?
        .weak()
        .upgrade()
        .ok_or_else(|| QUIET.to_string())?;
    let l = s.l;
    let has_that = s.top() >= 3 && !matches!(s.value(3), Value::Nil);
    let fn_idx = 2;
    // SAFETY: check callback is callable before looping.
    if unsafe { !lua_isfunction(l, fn_idx) } {
        return Ok(0);
    }
    for id in items {
        let Some(item_obj) = core.carried_object(id) else {
            continue;
        };
        // SAFETY: `l` is live; calling `fn(that_or_owner, item)` under traceback.
        unsafe {
            let top = lua_gettop(l);
            lua_pushcclosure(l, crate::engine::traceback, 0);
            lua_pushvalue(l, fn_idx);
            if has_that {
                lua_pushvalue(l, 3);
            } else {
                s.push_object(ObjectHandle(owner.clone()))?;
            }
            s.push_object(ObjectHandle(item_obj))?;
            if lua_pcall(l, 2, 1, top + 1) != 0 {
                lua_settop(l, top);
                return Err(crate::state::SCRIPT_ERROR.to_string());
            }
            let stop = lua_toboolean(l, -1) != 0;
            lua_settop(l, top);
            if stop {
                break;
            }
        }
    }
    Ok(0)
}

fn change_actor_or_npc(
    s: &mut Stack,
    actor_fn: fn(&mut noolith_data::game::actor::ActorCondition, f32),
    npc_fn: fn(&mut crate::game_object::GameObject, f32),
) -> Result<i32, String> {
    let (core, obj) = this_core(s)?;
    let dv = s.number_lenient(2) as f32;
    let id = obj.try_borrow().map_err(q)?.desc.id;
    if id == ACTOR_ID
        && let Some(p) = core.game_actor()
    {
        actor_fn(&mut p.borrow_mut().condition, dv);
    } else {
        npc_fn(&mut *obj.try_borrow_mut().map_err(q)?, dv);
    }
    Ok(0)
}

/// Chains Anomaly's `cast_*`, belt/ruck/slot, weapon/ammo/uses, and actor
/// condition methods onto `game_object` before `ClassBuilder::register`.
pub(crate) fn add_game_object(
    cls: ClassBuilder<'_, ObjectHandle>,
) -> ClassBuilder<'_, ObjectHandle> {
    cls
        // ---- `cast_*` family ----
        .function(
            "cast_InventoryItem",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let is_item = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Item))
                    || item_kind_for(c, &o) != ItemKind::Other;
                if is_item {
                    s.push_object(InventoryItemHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Weapon",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let is_wpn = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Weapon))
                    || matches!(
                        item_kind_for(c, &o),
                        ItemKind::Weapon | ItemKind::Knife | ItemKind::Binocular
                    );
                if is_wpn {
                    s.push_object(WeaponHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_WeaponMagazined",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let is_wpn = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Weapon))
                    || item_kind_for(c, &o) == ItemKind::Weapon;
                if is_wpn {
                    s.push_object(WeaponHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_WeaponMagazinedWGrenade",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let is_wpn = server_kind_for(c, id).is_some_and(|k| k.is(Kind::MagazinedWGL))
                    || item_kind_for(c, &o) == ItemKind::Weapon;
                if is_wpn {
                    s.push_object(WeaponHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_CustomOutfit",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let ok = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Outfit))
                    || item_kind_for(c, &o) == ItemKind::Outfit;
                if ok {
                    s.push_object(CustomOutfitHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Helmet",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let ok = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Helmet))
                    || item_kind_for(c, &o) == ItemKind::Helmet;
                if ok {
                    s.push_object(HelmetHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Artefact",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let ok = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Artefact))
                    || item_kind_for(c, &o) == ItemKind::Artefact;
                if ok {
                    s.push_object(ArtefactHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_EatableItem",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                let ok = item_kind_for(c, &o) == ItemKind::Eatable
                    || c.system_ini().borrow().line_exist(&sec, "max_uses")
                    || c.system_ini().borrow().line_exist(&sec, "eat_portions_num");
                if ok {
                    s.push_object(EatableItemHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Ammo",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let ok = server_kind_for(c, id).is_some_and(|k| k.is(Kind::Ammo))
                    || item_kind_for(c, &o) == ItemKind::Ammo;
                if ok {
                    s.push_object(WeaponAmmoHandle(InventoryItemHandle(o)))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_InventoryOwner",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let ok = id == ACTOR_ID
                    || server_kind_for(c, id).is_some_and(|k| k.is_trader() || k.is(Kind::Stalker));
                if ok {
                    s.push_object(InventoryOwnerHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Actor",
            f!(|s| {
                let (_, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id == ACTOR_ID {
                    s.push_object(ActorClassHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Stalker",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                if server_kind_for(c, id).is_some_and(|k| k.is(Kind::Stalker)) {
                    s.push_object(ObjectHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Monster",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                if server_kind_for(c, id).is_some_and(|k| k.is(Kind::MonsterBase)) {
                    s.push_object(ObjectHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_InventoryBox",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                if server_kind_for(c, id).is_some_and(|k| k.is(Kind::InventoryBox)) {
                    s.push_object(ObjectHandle(o))?;
                    Ok(1)
                } else {
                    nil(s)
                }
            }),
        )
        .function(
            "cast_Car",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(CarHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_Heli",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(HelicopterHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_PhysicObject",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(PhysicObjectHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_SpaceRestrictor",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(ObjectHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_CustomZone",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(ObjectHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_AnomalyZone",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(ObjectHandle(o))?;
                Ok(1)
            }),
        )
        .function(
            "cast_TorridZone",
            f!(|s| {
                let (_, o) = this_core(s)?;
                s.push_object(ObjectHandle(o))?;
                Ok(1)
            }),
        )
        // ---- Condition properties & methods ----
        .property(
            "satiety",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let v = if o.try_borrow().map_err(q)?.desc.id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().condition.satiety
                } else {
                    1.0
                };
                number(s, f64::from(v))
            }),
            Some(f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.satiety = clamp_f32(cond.satiety + dv, 0.0, 1.0),
                    |_, _| {},
                )
            })),
        )
        .function(
            "change_health",
            f!(|s| {
                let (core, obj) = this_core(s)?;
                let dv = s.number_lenient(2) as f32;
                let id = obj.try_borrow().map_err(q)?.desc.id;
                if id == ACTOR_ID
                    && let Some(p) = core.game_actor()
                {
                    let mut pb = p.borrow_mut();
                    pb.condition.health = clamp_f32(pb.condition.health + dv, 0.0, 1.0);
                } else if let Some(so) = core.alife().and_then(|a| a.object(id)) {
                    let mut sb = so.borrow_mut();
                    sb.health = clamp_f32(sb.health + dv, 0.0, 1.0);
                }
                Ok(0)
            }),
        )
        .function(
            "set_health_ex",
            f!(|s| {
                let (core, obj) = this_core(s)?;
                let v = clamp_f32(s.number_lenient(2) as f32, 0.0, 1.0);
                let id = obj.try_borrow().map_err(q)?.desc.id;
                if id == ACTOR_ID
                    && let Some(p) = core.game_actor()
                {
                    p.borrow_mut().condition.health = v;
                }
                if let Some(so) = core.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().health = v;
                }
                Ok(0)
            }),
        )
        .function(
            "change_power",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.power = clamp_f32(cond.power + dv, 0.0, 1.0),
                    |o, dv| o.power = clamp_f32(o.power + dv, 0.0, 1.0),
                )
            }),
        )
        .function(
            "change_satiety",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.satiety = clamp_f32(cond.satiety + dv, 0.0, 1.0),
                    |_, _| {},
                )
            }),
        )
        .function(
            "change_radiation",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.radiation = clamp_f32(cond.radiation + dv, 0.0, 1.0),
                    |o, dv| o.radiation = clamp_f32(o.radiation + dv, 0.0, 1.0),
                )
            }),
        )
        .function(
            "change_bleeding",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.bleeding = (cond.bleeding + dv).max(0.0),
                    |o, dv| o.bleeding = (o.bleeding + dv).max(0.0),
                )
            }),
        )
        .function(
            "change_psy_health",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |cond, dv| cond.psy_health = clamp_f32(cond.psy_health + dv, 0.0, 1.0),
                    |o, dv| o.psy_health = clamp_f32(o.psy_health + dv, 0.0, 1.0),
                )
            }),
        )
        .function(
            "change_morale",
            f!(|s| {
                change_actor_or_npc(
                    s,
                    |_, _| {},
                    |o, dv| o.morale = clamp_f32(o.morale + dv, -1.0, 1.0),
                )
            }),
        )
        .function(
            "get_bleeding",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let b = if o.try_borrow().map_err(q)?.desc.id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    p.borrow().condition.bleeding
                } else {
                    o.try_borrow().map_err(q)?.bleeding
                };
                number(s, f64::from(b))
            }),
        )
        // ---- Actor weight & movement parameters ----
        .function(
            "get_total_weight",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let w = if o.try_borrow().map_err(q)?.desc.id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    c.sync_actor_inventory();
                    p.borrow().inventory.total_weight()
                } else {
                    0.0
                };
                number(s, f64::from(w))
            }),
        )
        .function(
            "get_actor_max_weight",
            f!(|s| {
                let (c, _) = this_core(s)?;
                let w = c
                    .game_actor()
                    .map_or(50.0, |p| p.borrow().inventory.max_weight);
                number(s, f64::from(w))
            }),
        )
        .function(
            "set_actor_max_weight",
            f!(|s| {
                let (c, _) = this_core(s)?;
                if let Some(p) = c.game_actor() {
                    p.borrow_mut().inventory.max_weight = (s.number_lenient(2) as f32).max(0.0);
                }
                Ok(0)
            }),
        )
        .function(
            "get_actor_max_walk_weight",
            f!(|s| {
                let (c, _) = this_core(s)?;
                let w = c
                    .game_actor()
                    .map_or(60.0, |p| p.borrow().condition.max_walk_weight);
                number(s, f64::from(w))
            }),
        )
        .function(
            "set_actor_max_walk_weight",
            f!(|s| {
                let (c, _) = this_core(s)?;
                if let Some(p) = c.game_actor() {
                    p.borrow_mut().condition.max_walk_weight =
                        (s.number_lenient(2) as f32).max(0.0);
                }
                Ok(0)
            }),
        )
        .function(
            "get_actor_jump_speed",
            f!(|s| {
                let (_, o) = this_core(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.actor_jump_speed),
                )
            }),
        )
        .function(
            "set_actor_jump_speed",
            f!(|s| {
                let (_, o) = this_core(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .actor_jump_speed = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "get_actor_sprint_koef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.actor_sprint_koef),
                )
            }),
        )
        .function(
            "set_actor_sprint_koef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .actor_sprint_koef = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "get_actor_run_coef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.actor_run_coef),
                )
            }),
        )
        .function(
            "set_actor_run_coef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.actor_run_coef =
                    s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        .function(
            "get_actor_runback_coef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.actor_runback_coef),
                )
            }),
        )
        .function(
            "set_actor_runback_coef",
            f!(|s| {
                let (_, o) = this_core(s)?;
                o.try_borrow_mut()
                    .map_err(q)?
                    .world
                    .anomaly
                    .actor_runback_coef = s.number_lenient(2) as f32;
                Ok(0)
            }),
        )
        // ---- Belt, Ruck & Slot placement ----
        .function(
            "belt_count",
            f!(|s| {
                let (c, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    c.sync_actor_inventory();
                    number(s, p.borrow().inventory.belt().len() as f64)
                } else {
                    number(s, 0.0)
                }
            }),
        )
        .function(
            "object_on_belt",
            f!(|s| {
                let (c, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return nil(s);
                }
                let Some(p) = c.game_actor() else {
                    return nil(s);
                };
                c.sync_actor_inventory();
                let idx = f64_to_i32(s.number_lenient(2));
                let item = usize::try_from(idx)
                    .ok()
                    .and_then(|i| p.borrow().inventory.belt().into_iter().nth(i));
                match c.player_item_object(item) {
                    Some(obj) => {
                        s.push_object(ObjectHandle(obj))?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function(
            "item_on_belt",
            f!(|s| {
                let (c, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return nil(s);
                }
                let Some(p) = c.game_actor() else {
                    return nil(s);
                };
                c.sync_actor_inventory();
                let belt = p.borrow().inventory.belt();
                let item = match s.value(2) {
                    Value::Number(n) => usize::try_from(f64_to_i32(n))
                        .ok()
                        .and_then(|i| belt.into_iter().nth(i)),
                    Value::Str(sec) => belt.into_iter().find(|it| it.borrow().section == sec),
                    _ => None,
                };
                match c.player_item_object(item) {
                    Some(obj) => {
                        s.push_object(ObjectHandle(obj))?;
                        Ok(1)
                    }
                    None => nil(s),
                }
            }),
        )
        .function(
            "is_on_belt",
            f!(|s| {
                let (c, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return boolean(s, false);
                }
                let Some(target) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                c.sync_actor_inventory();
                let tid = target.try_borrow().map_err(q)?.desc.id;
                let on_belt = c
                    .player_item(tid)
                    .is_some_and(|pi| pi.borrow().place == Place::Belt);
                boolean(s, on_belt)
            }),
        )
        .function(
            "iterate_belt",
            f!(|s| {
                let (c, o) = this_core(s)?;
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return Ok(0);
                }
                let Some(p) = c.game_actor() else {
                    return Ok(0);
                };
                c.sync_actor_inventory();
                let belt = p.borrow().inventory.belt();
                let map = c.actor_items.borrow();
                let ids: Vec<u16> = belt
                    .into_iter()
                    .filter_map(|it| map.server_of.get(&it.borrow().id).copied())
                    .collect();
                drop(map);
                iterate_item_list(s, ids)
            }),
        )
        .function(
            "iterate_ruck",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let owner_id = o.try_borrow().map_err(q)?.desc.id;
                if owner_id == ACTOR_ID
                    && let Some(p) = c.game_actor()
                {
                    c.sync_actor_inventory();
                    let ruck = p.borrow().inventory.ruck();
                    let map = c.actor_items.borrow();
                    let ids: Vec<u16> = ruck
                        .into_iter()
                        .filter_map(|it| map.server_of.get(&it.borrow().id).copied())
                        .collect();
                    drop(map);
                    return iterate_item_list(s, ids);
                }
                let ids = c.carried_items(owner_id);
                iterate_item_list(s, ids)
            }),
        )
        .function(
            "move_to_belt",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return boolean(s, false);
                }
                c.sync_actor_inventory();
                let tid = target.try_borrow().map_err(q)?.desc.id;
                let ok = match (c.game_actor(), c.player_item(tid)) {
                    (Some(p), Some(pi)) => p.borrow_mut().inventory.to_belt(Some(&pi)),
                    _ => false,
                };
                boolean(s, ok)
            }),
        )
        .function(
            "move_to_ruck",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return boolean(s, false);
                }
                c.sync_actor_inventory();
                let tid = target.try_borrow().map_err(q)?.desc.id;
                let ok = match (c.game_actor(), c.player_item(tid)) {
                    (Some(p), Some(pi)) => p.borrow_mut().inventory.to_ruck(Some(&pi)),
                    _ => false,
                };
                boolean(s, ok)
            }),
        )
        .function(
            "move_to_slot",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let Some(target) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                if o.try_borrow().map_err(q)?.desc.id != ACTOR_ID {
                    return boolean(s, false);
                }
                c.sync_actor_inventory();
                let tid = target.try_borrow().map_err(q)?.desc.id;
                let ok = match (c.game_actor(), c.player_item(tid)) {
                    (Some(p), Some(pi)) => {
                        let base_slot = pi.borrow().info.as_ref().map_or(NO_SLOT, |i| i.slot);
                        let slot = if s.top() >= 3 && matches!(s.value(3), Value::Number(_)) {
                            f64_to_i32(s.number_lenient(3))
                        } else {
                            base_slot
                        };
                        if slot > NO_SLOT && slot < MAX_SLOT_COUNT {
                            p.borrow_mut().inventory.to_slot(Some(&pi), slot)
                        } else {
                            false
                        }
                    }
                    _ => false,
                };
                boolean(s, ok)
            }),
        )
        // ---- Weapon, Ammo & Uses on `game_object` ----
        .function(
            "get_ammo_in_magazine",
            f!(|s| {
                let (c, o) = this_core(s)?;
                number(s, f64::from(get_ammo_elapsed_val(c, &o)))
            }),
        )
        .function(
            "set_ammo_elapsed",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_ammo_elapsed_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function(
            "get_ammo_type",
            f!(|s| {
                let (c, o) = this_core(s)?;
                number(s, f64::from(get_ammo_type_val(c, &o)))
            }),
        )
        .function(
            "set_ammo_type",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_ammo_type_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function(
            "ammo_get_count",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let cnt = if let Some(pi) = c.player_item(id) {
                    pi.borrow().ammo
                } else {
                    c.alife()
                        .and_then(|a| a.object(id))
                        .map_or(1, |so| i32::from(so.borrow().ammo_left))
                };
                number(s, f64::from(cnt))
            }),
        )
        .function(
            "ammo_set_count",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let cnt = f64_to_i32(s.number_lenient(2)).max(0);
                if let Some(so) = c.alife().and_then(|a| a.object(id)) {
                    so.borrow_mut().ammo_left = cnt as u16;
                }
                if let Some(pi) = c.player_item(id) {
                    pi.borrow_mut().ammo = cnt;
                }
                Ok(0)
            }),
        )
        .function(
            "ammo_box_size",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(s, f64::from(ini_int(c, &sec, "box_size", 1).max(1)))
            }),
        )
        .function(
            "unload_magazine",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_ammo_elapsed_val(c, &o, 0);
                Ok(0)
            }),
        )
        .function(
            "force_unload_magazine",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_ammo_elapsed_val(c, &o, 0);
                Ok(0)
            }),
        )
        .function(
            "get_state",
            f!(|s| {
                let (_, o) = this_core(s)?;
                number(
                    s,
                    f64::from(o.try_borrow().map_err(q)?.world.anomaly.weapon_state),
                )
            }),
        )
        .function(
            "switch_state",
            f!(|s| {
                let (_, o) = this_core(s)?;
                o.try_borrow_mut().map_err(q)?.world.anomaly.weapon_state =
                    f64_to_i32(s.number_lenient(2));
                Ok(0)
            }),
        )
        .function(
            "get_main_weapon_type",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let sec = o.try_borrow().map_err(q)?.desc.section.clone();
                number(s, f64::from(ini_int(c, &sec, "ef_main_weapon_type", 0)))
            }),
        )
        .function(
            "weapon_in_grenade_mode",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let id = o.try_borrow().map_err(q)?.desc.id;
                let gl = c.player_item(id).is_some_and(|pi| pi.borrow().gl_mode);
                boolean(s, gl)
            }),
        )
        .function(
            "weapon_is_scope",
            f!(|s| {
                let (c, o) = this_core(s)?;
                boolean(s, (get_addon_flags_val(c, &o) & 1) != 0)
            }),
        )
        .function(
            "weapon_is_grenadelauncher",
            f!(|s| {
                let (c, o) = this_core(s)?;
                boolean(s, (get_addon_flags_val(c, &o) & 2) != 0)
            }),
        )
        .function(
            "weapon_is_silencer",
            f!(|s| {
                let (c, o) = this_core(s)?;
                boolean(s, (get_addon_flags_val(c, &o) & 4) != 0)
            }),
        )
        .function(
            "get_addon_flags",
            f!(|s| {
                let (c, o) = this_core(s)?;
                number(s, f64::from(get_addon_flags_val(c, &o)))
            }),
        )
        .function(
            "set_addon_flags",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_addon_flags_val(c, &o, f64_to_u32(s.number_lenient(2)) as u8);
                Ok(0)
            }),
        )
        .function(
            "weapon_addon_attach",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let Some(addon) = object_arg(s, 2) else {
                    return boolean(s, false);
                };
                let sec = addon.try_borrow().map_err(q)?.desc.section.clone();
                let cls = c
                    .system_ini()
                    .borrow()
                    .read_string(&sec, "class")
                    .unwrap_or("")
                    .to_string();
                let bit = match cls.as_str() {
                    "WP_SCOPE" => 1u8,
                    "WP_GLAUN" => 2u8,
                    "WP_SILEN" => 4u8,
                    _ => return boolean(s, false),
                };
                let cur = get_addon_flags_val(c, &o);
                set_addon_flags_val(c, &o, cur | bit);
                boolean(s, true)
            }),
        )
        .function(
            "weapon_addon_detach",
            f!(|s| {
                let (c, o) = this_core(s)?;
                let sec = s.string_lenient(2);
                let cls = c
                    .system_ini()
                    .borrow()
                    .read_string(&sec, "class")
                    .unwrap_or("")
                    .to_string();
                let bit = match cls.as_str() {
                    "WP_SCOPE" => 1u8,
                    "WP_GLAUN" => 2u8,
                    "WP_SILEN" => 4u8,
                    _ => 0u8,
                };
                if bit == 0 {
                    return boolean(s, false);
                }
                let cur = get_addon_flags_val(c, &o);
                set_addon_flags_val(c, &o, cur & !bit);
                boolean(s, true)
            }),
        )
        .function(
            "get_remaining_uses",
            f!(|s| {
                let (c, o) = this_core(s)?;
                number(s, f64::from(get_remaining_uses_val(c, &o)))
            }),
        )
        .function(
            "set_remaining_uses",
            f!(|s| {
                let (c, o) = this_core(s)?;
                set_remaining_uses_val(c, &o, f64_to_i32(s.number_lenient(2)));
                Ok(0)
            }),
        )
        .function(
            "get_max_uses",
            f!(|s| {
                let (c, o) = this_core(s)?;
                number(s, f64::from(get_max_uses_val(c, &o)))
            }),
        )
}

#[cfg(test)]
mod tests {
    use crate::engine::{DiskHost, Engine, FsDirEntry, FsMetadata, Host, LogLevel};
    use crate::game_object::ObjectSpawn;
    use std::cell::RefCell;

    #[test]
    fn marshal_round_trips_binary_strings_cycles_and_constants() {
        let (engine, _) = crate::engine::tests::engine(&[("configs/system.ltx", "[actor]\n")]);
        let res = engine
            .run_string(
                "local m = require('marshal') \
                 local fn_const = function() return 77 end \
                 local consts = { fn_const } \
                 local shared = { tag = 'leaf' } \
                 local root = { \
                     n1 = -42, n2 = 1000000, n3 = 3.25, b = true, \
                     raw = string.char(97, 0, 98, 255, 128, 99), \
                     left = shared, right = shared, fn_ref = fn_const \
                 } \
                 root.self_ref = root \
                 local bytes = m.encode(root, consts) \
                 local out = m.decode(bytes, consts) \
                 local cloned = m.clone(root, consts) \
                 return out.n1, out.n2, out.n3, #out.raw, string.byte(out.raw, 2), \
                        string.byte(out.raw, 4), tostring(out.left == out.right), \
                        tostring(out.self_ref == out), out.fn_ref(), \
                        tostring(cloned ~= root and cloned.self_ref == cloned)",
            )
            .unwrap();
        assert_eq!(
            res,
            [
                "-42", "1000000", "3.25", "6", "0", "255", "true", "true", "77", "true"
            ]
        );
        assert!(engine.run_string("marshal.decode('bad')").is_err());
    }

    #[test]
    fn lua_extensions_string_table_and_math_helpers_work() {
        let (engine, _) = crate::engine::tests::engine(&[("configs/system.ltx", "[actor]\n")]);
        let res = engine
            .run_string(
                "require('lua_extensions') \
                 local s = '  hello   world  ' \
                 local parts = {} \
                 for p in string.gsplit('a,b,c', ',', true) do parts[#parts + 1] = p end \
                 local t = { b = 20, a = 10, c = 30 } \
                 local ordered = {} \
                 for k, v in spairs(t) do ordered[#ordered + 1] = k .. '=' .. v end \
                 local cyc = { x = 5 } cyc.me = cyc \
                 local cp = table.copy(cyc) \
                 local inv = table.invert({ k1 = 'v1', k2 = 'v2' }) \
                 local rv, rk = table.random({ only = 99 }) \
                 return s:trim(), s:trim_w(), table.concat(parts, ':'), \
                        table.size(t), table.concat(ordered, ','), \
                        tostring(cp ~= cyc and cp.me == cp and cp.x == 5), \
                        inv.v2, rv, rk, \
                        math.clamp(15, 0, 10), math.round(2.346, 2), math.lerp(10, 20, 0.25), \
                        tostring(math.isnan(0/0)), tostring(math.isnan(1.5))",
            )
            .unwrap();
        assert_eq!(
            res,
            [
                "hello   world",
                "hello",
                "a:b:c",
                "3",
                "a=10,b=20,c=30",
                "true",
                "k2",
                "99",
                "only",
                "10",
                "2.35",
                "12.5",
                "true",
                "false",
            ]
        );
    }

    struct TempHost {
        disk: DiskHost,
        log: RefCell<Vec<String>>,
    }

    impl Host for TempHost {
        fn log(&self, level: LogLevel, text: &str) {
            self.log.borrow_mut().push(format!("{level:?}: {text}"));
        }
        fn read_file(&self, path: &str) -> Option<Vec<u8>> {
            self.disk.read_file(path)
        }
        fn list_files(&self, folder: &str, mask: &str) -> Vec<String> {
            self.disk.list_files(folder, mask)
        }
        fn file_exists(&self, path: &str) -> bool {
            self.disk.file_exists(path)
        }
        fn appdata_dir(&self) -> String {
            self.disk.appdata_dir()
        }
        fn fs_metadata(&self, path: &str) -> Option<FsMetadata> {
            self.disk.fs_metadata(path)
        }
        fn fs_read_dir(&self, path: &str) -> Result<Vec<FsDirEntry>, String> {
            self.disk.fs_read_dir(path)
        }
        fn fs_mkdir(&self, path: &str) -> Result<(), String> {
            self.disk.fs_mkdir(path)
        }
        fn fs_rmdir(&self, path: &str) -> Result<(), String> {
            self.disk.fs_rmdir(path)
        }
        fn fs_touch(
            &self,
            path: &str,
            atime: Option<u64>,
            mtime: Option<u64>,
        ) -> Result<(), String> {
            self.disk.fs_touch(path, atime, mtime)
        }
        fn write_file_bytes(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
            self.disk.write_file_bytes(path, bytes)
        }
    }

    #[test]
    fn sandboxed_lfs_and_ini_file_ex_read_write_work_and_block_escape() {
        let dir = std::env::temp_dir().join(format!("noolith-anom-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("configs")).unwrap();
        std::fs::create_dir_all(dir.join("appdata")).unwrap();
        std::fs::write(dir.join("configs/system.ltx"), b"[actor]\n").unwrap();

        let root_str = dir.to_str().unwrap().replace('\\', "/");
        let disk = DiskHost::default();
        disk.set_roots(&root_str, &format!("{root_str}/appdata"));
        let engine = Engine::new(
            Box::new(TempHost {
                disk,
                log: RefCell::new(Vec::new()),
            }),
            &root_str,
        );

        let res = engine
            .run_string(
                "local lfs = require('lfs') \
                 local ok_mk = lfs.mkdir('appdata/mcm') \
                 local ok_touch = lfs.touch('appdata/mcm/test.txt') \
                 local mode = lfs.attributes('appdata/mcm', 'mode') \
                 local fmode = lfs.attributes('appdata/mcm/test.txt', 'mode') \
                 local seen = {} \
                 for entry in lfs.dir('appdata/mcm') do seen[#seen + 1] = entry end \
                 local iter, dobj = lfs.dir('appdata/mcm') \
                 local first = dobj:next() \
                 dobj:close() \
                 local after_close = dobj:next() \
                 local esc_mk = lfs.mkdir('../outside_escape') \
                 local esc_attr = lfs.attributes('../../outside') \
                 local cfg = ini_file('appdata/axr_options.ltx', false, false) \
                 cfg:set_readonly(false) \
                 cfg:w_bool('options', 'debug_hud', true) \
                 cfg:w_u32('options', 'fov', 75) \
                 cfg:w_float('options', 'hud_fov', 0.65) \
                 local saved = cfg:save() \
                 local re = ini_file('appdata/axr_options.ltx', true) \
                 local secs = {} \
                 re:section_for_each(function(sec) secs[#secs + 1] = sec end) \
                 local tbl = re:collect_section('options') \
                 return tostring(ok_mk), tostring(ok_touch), mode, fmode, \
                        table.concat(seen, ','), first, tostring(after_close), \
                        tostring(esc_mk), tostring(esc_attr), tostring(saved), \
                        table.concat(secs, ','), tostring(re:r_bool_ex('options', 'debug_hud', false)), \
                        re:r_u32('options', 'fov'), tbl.fov",
            )
            .unwrap();
        assert_eq!(
            res,
            [
                "true",
                "true",
                "directory",
                "file",
                ".,..,test.txt",
                ".",
                "nil",
                "nil",
                "nil",
                "true",
                "options",
                "true",
                "75",
                "75",
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn anomaly_classes_casts_lights_ray_pick_and_postprocess_work() {
        let mut engine = crate::engine::tests::engine(&[
            ("scripts/_g.script", ""),
            (
                "configs/system.ltx",
                "[inventory]\nslots_count = 16\n\
             [actor]\n\
             [wpn_ak74]\nclass = WP_AK74\ninv_grid_x = 0\ninv_weight = 3.3\ncost = 4000\nslot = 2\nammo_mag_size = 30\nrpm = 650\n\
             [medkit_army]\nclass = II_MEDKI\ninv_grid_x = 0\ninv_weight = 0.3\ncost = 900\nmax_uses = 3\n\
             [backpack_1]\nclass = E_STLK\ninv_grid_x = 0\ninv_weight = 1.2\ncost = 1500\nslot = 13\nburn_protection = 0.4\n",
            ),
        ])
        .0;
        assert!(engine.start());

        let catalogue = std::rc::Rc::new(noolith_data::game::items::ItemCatalogue::new(Some(
            std::rc::Rc::new(engine.system_ini().borrow().clone()),
        )));
        let actor = std::rc::Rc::new(std::cell::RefCell::new(
            noolith_data::game::actor::Actor::default(),
        ));
        actor.borrow_mut().inventory.set_catalogue(Some(catalogue));
        let bp = actor
            .borrow_mut()
            .inventory
            .add("backpack_1", false)
            .unwrap();
        // Slot 14 (LTX `slot = 13` + 1) equips cleanly with `[inventory] slots_count = 16`!
        assert!(actor.borrow_mut().inventory.to_slot(Some(&bp), 14));
        engine.set_game_actor(Some(actor));

        engine.spawn_object(ObjectSpawn {
            id: 0,
            name: "actor".to_string(),
            section: "actor".to_string(),
            position: [0.0, 0.0, 0.0],
            ..ObjectSpawn::default()
        });
        engine.spawn_object(ObjectSpawn {
            id: 10,
            name: "ak".to_string(),
            section: "wpn_ak74".to_string(),
            position: [0.0, 0.0, 5.0],
            ..ObjectSpawn::default()
        });
        engine.spawn_object(ObjectSpawn {
            id: 11,
            name: "med".to_string(),
            section: "medkit_army".to_string(),
            position: [2.0, 0.0, 0.0],
            ..ObjectSpawn::default()
        });

        let res = engine
            .run_string(
                "local act = level.object_by_id(0) \
                 local ak = level.object_by_id(10) \
                 local med = level.object_by_id(11) \
                 local c_wpn = ak:cast_Weapon() \
                 c_wpn:SetAmmoMagSize(45) \
                 ak:set_ammo_elapsed(28) \
                 local c_eat = med:cast_EatableItem() \
                 c_eat:SetRemainingUses(2) \
                 act:set_health_ex(0.6) \
                 local cond = act:cast_Actor():conditions() \
                 cond:ChangeHealth(0.15) \
                 local l = ScriptLight() \
                 l.range = 18.5 \
                 l:set_position(vector():set(1, 2, 3)) \
                 l:update() \
                 weather.set_value_numric('fog_density', 0.4) \
                 weather.boost_value('fog_density', 0.1) \
                 local rp = level.ray_pick(vector():set(0, 0.9, 0), vector():set(0, 0, 1), 20, 0, act) \
                 local ui = game.world2ui(vector():set(0, 0, 10)) \
                 local dur = game.play_hud_motion(2, 'medkit_army', 'anm_use', true, 1.0) \
                 local eff_p = effector_params() \
                 eff_p.color_base = color(0.5, 0.5, 0.5) \
                 eff_p.noise = noise(0.8, 0.4, 30) \
                 eff_p.dual = duality(0.02, 0.02) \
                 return c_wpn:GetAmmoMagSize(), c_wpn:RPM(), c_eat:GetMaxUses(), \
                        c_eat:GetRemainingUses(), math.round(cond:GetHealth(), 2), \
                        math.round(weather.get_value_numeric('fog_density'), 2), \
                        rp:get_object():name(), math.round(ui.x), math.round(ui.y), dur, \
                        tostring(main_hud_shown())",
            )
            .unwrap();
        assert_eq!(
            res,
            [
                "45", "650", "3", "2", "0.75", "0.5", "ak", "512", "384", "500", "true"
            ]
        );
        assert_eq!(engine.core().script_lights.borrow().len(), 1);
    }
}
