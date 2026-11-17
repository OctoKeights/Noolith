//! Game materials, bullets and the condition of people and monsters through the
//! C interface.
//!
//! `NoolithMaterials` is gamemtl.xr (`noolith_data::game_materials`).
//! `NoolithBullet` is `game::Bullet`, a shot's flight that the front end ray
//! casts. `NoolithCreature` is `game::EntityCondition` with its bones' armour,
//! what Unreal's `UNoolithHealthComponent` used to keep.

use crate::ini::NoolithIni;
use crate::{Kept, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::game::combat::{ArmorFormula, BoneProtections, EntityCondition, Hit, HitType};
use noolith_data::game::weapon::{BallisticsConfig, Bullet, Impact, Shot};
use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::text::to_game_bytes;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

// ---- Shots, hits and the ballistics ----

/// A bullet fired (`game::Shot`), for the front end's ballistics.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithShot {
    pub origin: [f32; 3],
    pub direction: [f32; 3],
    pub speed: f32,
    pub power: f32,
    pub impulse: f32,
    pub max_distance: f32,
    pub armor_piercing: f32,
    /// Shadow of Chernobyl's `k_pierce`.
    pub pierce: f32,
    pub air_resistance: f32,
    /// One of the `NOOLITH_HIT_*` kinds.
    pub kind: i32,
    pub tracer: bool,
    pub ricochet: bool,
    pub explosive: bool,
    pub magnetic_beam: bool,
    pub aim_bullet: bool,
    pub wallmark_size: f32,
    pub tracer_color: i32,
    pub shot_number: i32,
    pub who: u32,
    pub weapon: u32,
}

/// A hit (`game::Hit`) on the player, a person or a monster.
#[repr(C)]
pub struct NoolithHit {
    /// One of the `NOOLITH_HIT_*` kinds.
    pub kind: i32,
    pub power: f32,
    pub impulse: f32,
    /// The bullet's `k_ap`.
    pub armor_piercing: f32,
    /// The bone hit, in lower case. Empty for the whole body.
    pub bone: NoolithStr,
    pub direction: [f32; 3],
    /// The object id of whoever hit. 0xFFFF for no one.
    pub who: u32,
    pub weapon: u32,
    /// True for the first, aimed bullet.
    pub aim_bullet: bool,
    pub add_wound: bool,
}

/// The world's ballistics (`[bullet_manager]`).
#[repr(C)]
pub struct NoolithBallistics {
    pub gravity: f32,
    pub air_resistance_k: f32,
    pub min_bullet_speed: f32,
    pub collision_energy_min: f32,
    pub collision_energy_max: f32,
    pub hit_probability_max_dist: f32,
    pub tracer_width: f32,
    pub tracer_length_max: f32,
    pub tracer_length_min: f32,
    /// `bullet_velocity_time_factor`.
    pub time_factor: f32,
    /// Shadow of Chernobyl's rule for the materials' shoot factors.
    pub shadow_of_chernobyl: bool,
}

// ---- Game materials ----

/// The game's materials (gamemtl.xr).
pub struct NoolithMaterials {
    pub(crate) library: Rc<GameMaterialLibrary>,
    kept: Kept,
}

/// A game material's properties.
#[repr(C)]
pub struct NoolithMaterial {
    pub id: u32,
    /// The material's name, such as "materials\\earth".
    pub name: NoolithStr,
    /// `NOOLITH_MATERIAL_*` flags.
    pub flags: u32,
    pub friction: f32,
    pub damping: f32,
    /// 1 when walking through it doesn't slow anyone down.
    pub flotation: f32,
    pub sound_occlusion: f32,
    /// The armour piercing a bullet needs to go through it. 0 lets bullets through
    /// freely.
    pub shoot_factor: f32,
    pub bounce_damage_factor: f32,
    /// How much sight passes through it.
    pub vis_transparency: f32,
    /// The health lost each second standing in it.
    pub injurious_speed: f32,
    /// The speed a bullet loses each metre inside it.
    pub density_factor: f32,
}

unsafe fn materials<'a>(handle: *const NoolithMaterials) -> Result<&'a NoolithMaterials, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no materials".to_string()) }
}

/// Reads the game materials from gamemtl.xr's bytes. Returns null, with the
/// reason, if they don't read.
///
/// # Safety
/// Every pointer of the interface is either null or valid, as the header says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_load(bytes: NoolithStr) -> *mut NoolithMaterials {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let mut library = GameMaterialLibrary::default();
            library.load(bytes.bytes())?;
            Ok(Box::into_raw(Box::new(NoolithMaterials {
                library: Rc::new(library),
                kept: Kept::default(),
            })))
        })
    }
}

/// Reads the game materials from a gamemtl.xr on disk (a UTF-8 path).
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_open(path: NoolithStr) -> *mut NoolithMaterials {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let path = path.path();
            let bytes = std::fs::read(&path).map_err(|error| format!("{path}: {error}"))?;
            let mut library = GameMaterialLibrary::default();
            library.load(&bytes)?;
            Ok(Box::into_raw(Box::new(NoolithMaterials {
                library: Rc::new(library),
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `materials` is null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_free(materials: *mut NoolithMaterials) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !materials.is_null() {
            drop(Box::from_raw(materials));
        }
    }
}

/// Returns how many materials there are. Their indices run from 0 to count - 1,
/// in the file's order.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_count(handle: *const NoolithMaterials) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(materials(handle)?.library.materials().len())) }
}

/// Gives the material at an index. Returns false if there is none. Its name
/// lives in the handle until the handle's next call that gives text.
///
/// # Safety
/// As [`noolith_materials_load`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_get(
    handle: *const NoolithMaterials,
    index: usize,
    out: *mut NoolithMaterial,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = materials(handle)?;
            let Some(m) = handle.library.materials().get(index) else {
                return Ok(false);
            };
            let [name] = handle.kept.keep([&m.name]);
            if let Some(out) = out.as_mut() {
                *out = NoolithMaterial {
                    id: m.id,
                    name,
                    flags: m.flags,
                    friction: m.friction,
                    damping: m.damping,
                    flotation: m.flotation,
                    sound_occlusion: m.sound_occlusion,
                    shoot_factor: m.shoot_factor,
                    bounce_damage_factor: m.bounce_damage_factor,
                    vis_transparency: m.vis_transparency,
                    injurious_speed: m.injurious_speed,
                    density_factor: m.density_factor,
                };
            }
            Ok(true)
        })
    }
}

/// Returns the index of the material with this name, in any case, or -1.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_index_of(
    handle: *const NoolithMaterials,
    name: NoolithStr,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            Ok(materials(handle)?
                .library
                .index_of(&name.game())
                .map_or(-1, |i| i as i32))
        })
    }
}

/// Returns the index of the material with this id, or -1.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_index_of_id(
    handle: *const NoolithMaterials,
    id: u32,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            Ok(materials(handle)?
                .library
                .index_of_id(id)
                .map_or(-1, |i| i as i32))
        })
    }
}

pub const NOOLITH_PAIR_STEP_SOUNDS: i32 = 0;
pub const NOOLITH_PAIR_BREAKING_SOUNDS: i32 = 1;
pub const NOOLITH_PAIR_COLLIDE_SOUNDS: i32 = 2;
pub const NOOLITH_PAIR_COLLIDE_PARTICLES: i32 = 3;
pub const NOOLITH_PAIR_COLLIDE_MARKS: i32 = 4;

/// Gives each name of a list of two materials' pair (by index) to `each`.
/// `kind` is one of `NOOLITH_PAIR_*`. Returns how many, or -1 if the two have
/// no pair.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_pair_list(
    handle: *const NoolithMaterials,
    index0: i32,
    index1: i32,
    kind: i32,
    each: NoolithEachStr,
    user: *mut c_void,
) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(-1, || {
            let handle = materials(handle)?;
            let (Ok(a), Ok(b)) = (usize::try_from(index0), usize::try_from(index1)) else {
                return Ok(-1);
            };
            let Some(pair) = handle.library.pair(a, b) else {
                return Ok(-1);
            };
            let list = match kind {
                NOOLITH_PAIR_STEP_SOUNDS => &pair.step_sounds,
                NOOLITH_PAIR_BREAKING_SOUNDS => &pair.breaking_sounds,
                NOOLITH_PAIR_COLLIDE_SOUNDS => &pair.collide_sounds,
                NOOLITH_PAIR_COLLIDE_PARTICLES => &pair.collide_particles,
                NOOLITH_PAIR_COLLIDE_MARKS => &pair.collide_marks,
                _ => return Err(format!("no pair list {kind}")),
            };
            for name in list {
                each_text(each, user, name);
            }
            Ok(list.len() as i32)
        })
    }
}

/// Returns how many pairs there are. `noolith_materials_pair_at` gives each
/// pair's two material ids.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_pair_count(handle: *const NoolithMaterials) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0, || Ok(materials(handle)?.library.pairs().len())) }
}

/// # Safety
/// As [`noolith_materials_load`]; the out pointers may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_materials_pair_at(
    handle: *const NoolithMaterials,
    index: usize,
    id0: *mut u32,
    id1: *mut u32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let Some(pair) = materials(handle)?.library.pairs().get(index) else {
                return Ok(false);
            };
            if let Some(id0) = id0.as_mut() {
                *id0 = pair.mtl0;
            }
            if let Some(id1) = id1.as_mut() {
                *id1 = pair.mtl1;
            }
            Ok(true)
        })
    }
}

/// Returns a number from 0 to n - 1 from the game's own generator (X-Ray's
/// `::Random.randI`). X-Ray picks an impact's sound or particles from a pair's
/// list this way.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_random_int(n: i32) -> i32 {
    guard(0, || Ok(noolith_data::game::combat::random_int(n)))
}

// ---- Bullets ----

/// A bullet in flight.
pub struct NoolithBullet {
    bullet: RefCell<Bullet>,
    kept: Kept,
}

/// What a bullet did where it met a surface.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithImpact {
    /// The hit's power, for something alive or breakable.
    pub power: f32,
    /// How hard it pushed the object.
    pub impulse: f32,
    pub stopped: bool,
    /// True if it flew off in a new direction.
    pub ricochet: bool,
    /// True if it went through.
    pub pierced: bool,
    /// True if the material doesn't stop bullets at all, such as bushes.
    pub passed: bool,
}

pub(crate) fn hit_type(kind: i32) -> HitType {
    match kind {
        0 => HitType::Burn,
        1 => HitType::Shock,
        2 => HitType::ChemicalBurn,
        3 => HitType::Radiation,
        4 => HitType::Telepatic,
        5 => HitType::Wound,
        7 => HitType::Strike,
        8 => HitType::Explosion,
        9 => HitType::Wound2,
        10 => HitType::LightBurn,
        11 => HitType::PhysicStrike,
        _ => HitType::FireWound,
    }
}

unsafe fn bullet<'a>(handle: *const NoolithBullet) -> Result<&'a NoolithBullet, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no bullet".to_string()) }
}

/// Fires a bullet: a shot of the weapon's frame under the world's ballistics.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_new(
    shot: *const NoolithShot,
    ballistics: *const NoolithBallistics,
) -> *mut NoolithBullet {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let s = shot.as_ref().ok_or("no shot")?;
            let b = ballistics.as_ref().ok_or("no ballistics")?;
            let shot = Shot {
                origin: s.origin,
                direction: s.direction,
                speed: s.speed,
                power: s.power,
                impulse: s.impulse,
                max_distance: s.max_distance,
                armor_piercing: s.armor_piercing,
                pierce: s.pierce,
                air_resistance: s.air_resistance,
                kind: hit_type(s.kind),
                tracer: s.tracer,
                ricochet: s.ricochet,
                explosive: s.explosive,
                magnetic_beam: s.magnetic_beam,
                aim_bullet: s.aim_bullet,
                wallmark_size: s.wallmark_size,
                tracer_color: s.tracer_color,
                shot_number: s.shot_number,
                who: s.who,
                weapon: s.weapon,
            };
            let config = BallisticsConfig {
                gravity: b.gravity,
                air_resistance_k: b.air_resistance_k,
                min_bullet_speed: b.min_bullet_speed,
                collision_energy_min: b.collision_energy_min,
                collision_energy_max: b.collision_energy_max,
                hit_probability_max_dist: b.hit_probability_max_dist,
                tracer_width: b.tracer_width,
                tracer_length_max: b.tracer_length_max,
                tracer_length_min: b.tracer_length_min,
                time_factor: b.time_factor,
                shadow_of_chernobyl: b.shadow_of_chernobyl,
            };
            Ok(Box::into_raw(Box::new(NoolithBullet {
                bullet: RefCell::new(Bullet::new(&shot, &config)),
                kept: Kept::default(),
            })))
        })
    }
}

/// # Safety
/// `bullet` is null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_free(bullet: *mut NoolithBullet) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !bullet.is_null() {
            drop(Box::from_raw(bullet));
        }
    }
}

/// Moves the bullet on over a frame and gives the stretch it covers, for the
/// front end's ray cast. Returns false once it has stopped flying.
///
/// # Safety
/// As [`noolith_materials_load`]; `from` and `to` point at three floats each.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_advance(
    handle: *const NoolithBullet,
    delta_seconds: f32,
    from: *mut f32,
    to: *mut f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let (flying, a, b) = bullet(handle)?.bullet.borrow_mut().advance(delta_seconds);
            if let Some(from) = from.cast::<[f32; 3]>().as_mut() {
                *from = a;
            }
            if let Some(to) = to.cast::<[f32; 3]>().as_mut() {
                *to = b;
            }
            Ok(flying)
        })
    }
}

/// Returns true once it has stopped: spent, too slow or too far.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_done(handle: *const NoolithBullet) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(true, || Ok(bullet(handle)?.bullet.borrow().done())) }
}

/// Says whether a bullet that reaches the player hits them, from the
/// difficulty's probability, the weapon's, the shooter's factor and the
/// distance to the player in metres.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_hits_actor(
    handle: *const NoolithBullet,
    actor_probability: f32,
    weapon_probability: f32,
    shooter_factor: f32,
    distance: f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(true, || {
            Ok(bullet(handle)?.bullet.borrow().hits_actor(
                actor_probability,
                weapon_probability,
                shooter_factor,
                distance,
            ))
        })
    }
}

/// The bullet meets a surface (in X-Ray space) of a game material, given by its
/// index in `materials` (-1 or a null `materials` for none). Gives what it does
/// there, and the bullet flies on from there accordingly.
///
/// # Safety
/// As [`noolith_materials_load`]; `point` and `normal` point at three floats;
/// `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_hit_surface(
    handle: *const NoolithBullet,
    point: *const f32,
    normal: *const f32,
    materials: *const NoolithMaterials,
    material: i32,
    out: *mut NoolithImpact,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let point = point.cast::<[f32; 3]>().as_ref().ok_or("no point")?;
            let normal = normal.cast::<[f32; 3]>().as_ref().ok_or("no normal")?;
            let found: Option<&GameMaterial> = materials.as_ref().and_then(|m| {
                usize::try_from(material)
                    .ok()
                    .and_then(|i| m.library.materials().get(i))
            });
            let impact: Impact = bullet(handle)?
                .bullet
                .borrow_mut()
                .hit_surface(point, normal, found);
            if let Some(out) = out.as_mut() {
                *out = NoolithImpact {
                    power: impact.power,
                    impulse: impact.impulse,
                    stopped: impact.stopped,
                    ricochet: impact.ricochet,
                    pierced: impact.pierced,
                    passed: impact.passed,
                };
            }
            Ok(true)
        })
    }
}

/// Gives the hit an impact makes on a bone (lower case; empty for the whole
/// body). The bone's text lives in the bullet until its next `make_hit`.
///
/// # Safety
/// As [`noolith_materials_load`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_bullet_make_hit(
    handle: *const NoolithBullet,
    impact: *const NoolithImpact,
    bone: NoolithStr,
    out: *mut NoolithHit,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let handle = bullet(handle)?;
            let i = impact.as_ref().ok_or("no impact")?;
            let impact = Impact {
                power: i.power,
                impulse: i.impulse,
                stopped: i.stopped,
                ricochet: i.ricochet,
                pierced: i.pierced,
                passed: i.passed,
            };
            let hit = handle.bullet.borrow().make_hit(&impact, &bone.game());
            let [bone] = handle.kept.keep([&hit.bone]);
            if let Some(out) = out.as_mut() {
                *out = NoolithHit {
                    kind: hit.kind as i32,
                    power: hit.power,
                    impulse: hit.impulse,
                    armor_piercing: hit.armor_piercing,
                    bone,
                    direction: hit.direction,
                    who: hit.who,
                    weapon: hit.weapon,
                    aim_bullet: hit.aim_bullet,
                    add_wound: hit.add_wound,
                };
            }
            Ok(true)
        })
    }
}

// ---- People and monsters ----

/// The condition of a person or a monster: health, wounds, immunities and the
/// bones' armour.
pub struct NoolithCreature {
    condition: RefCell<EntityCondition>,
    body_material: Vec<u8>,
}

unsafe fn creature<'a>(handle: *const NoolithCreature) -> Result<&'a NoolithCreature, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no creature".to_string()) }
}

/// Makes the condition of a section of the game's system.ltx, from its
/// `condition_sect`, immunities, damage by bone and `bones_protection_sect`.
/// Returns null if there is no such section.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_new(
    ini: *const NoolithIni,
    section: NoolithStr,
) -> *mut NoolithCreature {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            let ini = &ini.as_ref().ok_or("no ini")?.ini;
            let s = noolith_data::text::lower(&section.game());
            if s.is_empty() || !ini.section_exist(&s) {
                return Ok(std::ptr::null_mut());
            }
            let mut condition = EntityCondition::default();
            condition.load(ini, &s);
            // What its body is to a bullet: stalkers are human, and monsters go by their
            // build (X-Ray's bones' materials).
            let stalker = ini
                .read_string(&s, "class")
                .is_some_and(|class| class == "AI_STL_S" || class == "AI_STL");
            if let Some(bones) = ini.read_string(&s, "bones_protection_sect") {
                let mut armor = BoneProtections::default();
                armor.formula = ArmorFormula::Npc;
                armor.load(ini, bones);
                condition.bone_armor = Some(Rc::new(armor));
            }
            let body_material = to_game_bytes(if stalker {
                "creatures\\human"
            } else {
                "creatures\\medium"
            });
            Ok(Box::into_raw(Box::new(NoolithCreature {
                condition: RefCell::new(condition),
                body_material,
            })))
        })
    }
}

/// # Safety
/// `creature` is null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_free(creature: *mut NoolithCreature) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !creature.is_null() {
            drop(Box::from_raw(creature));
        }
    }
}

/// Returns the game material of its body, such as "creatures\\human" or
/// "creatures\\medium".
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_body_material(
    handle: *const NoolithCreature,
) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(NoolithStr::EMPTY, || {
            Ok(NoolithStr::of(&creature(handle)?.body_material))
        })
    }
}

/// Applies a hit. Returns true if it killed them.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_hit(
    handle: *const NoolithCreature,
    hit: *const NoolithHit,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let h = hit.as_ref().ok_or("no hit")?;
            let hit = Hit {
                kind: hit_type(h.kind),
                power: h.power,
                impulse: h.impulse,
                armor_piercing: h.armor_piercing,
                bone: h.bone.game(),
                direction: h.direction,
                who: h.who,
                weapon: h.weapon,
                aim_bullet: h.aim_bullet,
                add_wound: h.add_wound,
            };
            let mut c = creature(handle)?.condition.borrow_mut();
            if !c.alive() {
                return Ok(false);
            }
            c.apply_hit(&hit, None, None);
            Ok(!c.alive())
        })
    }
}

/// Moves the condition on by game seconds: wounds bleed and health comes back.
/// Returns true if that killed them.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_update(
    handle: *const NoolithCreature,
    game_seconds: f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(false, || {
            let mut c = creature(handle)?.condition.borrow_mut();
            if !c.alive() {
                return Ok(false);
            }
            c.update(game_seconds);
            Ok(!c.alive())
        })
    }
}

/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_alive(handle: *const NoolithCreature) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(false, || Ok(creature(handle)?.condition.borrow().alive())) }
}

/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_health(handle: *const NoolithCreature) -> f32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { guard(0.0, || Ok(creature(handle)?.condition.borrow().health)) }
}

/// Returns who hit them last, as an object id (0xFFFF for no one).
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_last_hitter(handle: *const NoolithCreature) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0xFFFF, || {
            Ok(creature(handle)?.condition.borrow().last_hitter)
        })
    }
}

/// Makes them dead without a hit, for a body the level starts with.
///
/// # Safety
/// As [`noolith_materials_load`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_creature_set_dead(handle: *const NoolithCreature) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard((), || {
            creature(handle)?.condition.borrow_mut().health = 0.0;
            Ok(())
        })
    }
}

/// Seeds the game's generator, for tests and tools that compare runs.
#[unsafe(no_mangle)]
pub extern "C" fn noolith_seed_random(seed: u32) {
    guard((), || {
        noolith_data::game::combat::seed_game_random(seed);
        Ok(())
    })
}
