//! The game materials, bullets and the conditions of people and monsters through the C
//! interface: `NoolithMaterials` (gamemtl.xr, `noolith_data::game_materials`), `NoolithBullet`
//! (game::Bullet: a shot's flight, which the front end ray casts) and `NoolithCreature`
//! (game::EntityCondition with its bone armour: what Unreal's UNoolithHealthComponent kept).

use crate::ini::NoolithIni;
use crate::{each_text, guard, Kept, NoolithEachStr, NoolithStr};
use noolith_data::game::combat::{ArmorFormula, BoneProtections, EntityCondition, Hit, HitType};
use noolith_data::game::weapon::{BallisticsConfig, Bullet, Impact, Shot};
use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::text::to_game_bytes;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

// ---- shots, hits, the ballistics ----

/// A bullet fired (game::Shot): for the front end's ballistics.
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
    /// Shadow of Chernobyl's k_pierce
    pub pierce: f32,
    pub air_resistance: f32,
    /// NOOLITH_HIT_*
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

/// A hit (game::Hit): on the player, on a person or a monster.
#[repr(C)]
pub struct NoolithHit {
    /// NOOLITH_HIT_*
    pub kind: i32,
    pub power: f32,
    pub impulse: f32,
    /// the bullet's k_ap
    pub armor_piercing: f32,
    /// the bone hit (lower case), empty for none (the whole body)
    pub bone: NoolithStr,
    pub direction: [f32; 3],
    /// the hitter's object id (0xFFFF: none)
    pub who: u32,
    pub weapon: u32,
    /// the first, aimed bullet
    pub aim_bullet: bool,
    pub add_wound: bool,
}

/// The world's ballistics ([bullet_manager]).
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
    /// bullet_velocity_time_factor
    pub time_factor: f32,
    /// Shadow of Chernobyl's rule for materials' shoot factors
    pub shadow_of_chernobyl: bool,
}

// ---- the game materials ------------------------------------------------------------------

/// The game's materials (gamemtl.xr).
pub struct NoolithMaterials {
    pub(crate) library: Rc<GameMaterialLibrary>,
    kept: Kept,
}

/// A game material's properties.
#[repr(C)]
pub struct NoolithMaterial {
    pub id: u32,
    /// "materials\\earth"
    pub name: NoolithStr,
    /// NOOLITH_MATERIAL_*
    pub flags: u32,
    pub friction: f32,
    pub damping: f32,
    /// 1: no slow-down walking through it
    pub flotation: f32,
    pub sound_occlusion: f32,
    /// the armour piercing a bullet needs to go through (0: shot through freely)
    pub shoot_factor: f32,
    pub bounce_damage_factor: f32,
    /// how much sight passes through
    pub vis_transparency: f32,
    /// health lost a second standing in it
    pub injurious_speed: f32,
    /// speed a bullet loses a metre inside it
    pub density_factor: f32,
}

unsafe fn materials<'a>(handle: *const NoolithMaterials) -> Result<&'a NoolithMaterials, String> {
    handle.as_ref().ok_or_else(|| "no materials".to_string())
}

/// The game materials from gamemtl.xr's bytes; null (and why) if they don't read.
///
/// # Safety
/// Every pointer of the interface is either null or valid, as the header says.
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_load(bytes: NoolithStr) -> *mut NoolithMaterials {
    guard(std::ptr::null_mut(), || {
        let mut library = GameMaterialLibrary::default();
        library.load(bytes.bytes())?;
        Ok(Box::into_raw(Box::new(NoolithMaterials {
            library: Rc::new(library),
            kept: Kept::default(),
        })))
    })
}

/// The game materials from a gamemtl.xr on disk (UTF-8).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_open(path: NoolithStr) -> *mut NoolithMaterials {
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

/// # Safety
/// `materials` is null or a handle not yet freed.
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_free(materials: *mut NoolithMaterials) {
    if !materials.is_null() {
        drop(Box::from_raw(materials));
    }
}

/// How many materials there are (their indices are 0 to count - 1, in the file's order).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_count(handle: *const NoolithMaterials) -> usize {
    guard(0, || Ok(materials(handle)?.library.materials().len()))
}

/// A material by index; false if there is none. Its name lives in the handle until its next
/// call that gives text.
///
/// # Safety
/// As [`noolith_materials_load`]; `out` may be null.
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_get(
    handle: *const NoolithMaterials,
    index: usize,
    out: *mut NoolithMaterial,
) -> bool {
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

/// The index of the material of that name (any case); -1 if none.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_index_of(
    handle: *const NoolithMaterials,
    name: NoolithStr,
) -> i32 {
    guard(-1, || {
        Ok(materials(handle)?
            .library
            .index_of(&name.game())
            .map_or(-1, |i| i as i32))
    })
}

/// The index of the material with that id; -1 if none.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_index_of_id(
    handle: *const NoolithMaterials,
    id: u32,
) -> i32 {
    guard(-1, || {
        Ok(materials(handle)?
            .library
            .index_of_id(id)
            .map_or(-1, |i| i as i32))
    })
}

pub const NOOLITH_PAIR_STEP_SOUNDS: i32 = 0;
pub const NOOLITH_PAIR_BREAKING_SOUNDS: i32 = 1;
pub const NOOLITH_PAIR_COLLIDE_SOUNDS: i32 = 2;
pub const NOOLITH_PAIR_COLLIDE_PARTICLES: i32 = 3;
pub const NOOLITH_PAIR_COLLIDE_MARKS: i32 = 4;

/// A list of the pair of two materials (by index), each name through `each`; how many (-1 if
/// the two have no pair). `kind`: NOOLITH_PAIR_*.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_pair_list(
    handle: *const NoolithMaterials,
    index0: i32,
    index1: i32,
    kind: i32,
    each: NoolithEachStr,
    user: *mut c_void,
) -> i32 {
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

/// How many pairs there are, and the pair at an index: its two materials' ids.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_pair_count(handle: *const NoolithMaterials) -> usize {
    guard(0, || Ok(materials(handle)?.library.pairs().len()))
}

/// # Safety
/// As [`noolith_materials_load`]; the out pointers may be null.
#[no_mangle]
pub unsafe extern "C" fn noolith_materials_pair_at(
    handle: *const NoolithMaterials,
    index: usize,
    id0: *mut u32,
    id1: *mut u32,
) -> bool {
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

/// A number from the game's own generator, 0 to n - 1 (X-Ray's ::Random.randI): how X-Ray
/// picks an impact's sound or particles from a pair's list.
#[no_mangle]
pub extern "C" fn noolith_random_int(n: i32) -> i32 {
    guard(0, || Ok(noolith_data::game::combat::random_int(n)))
}

// ---- bullets --------------------------------------------------------------------------------

/// A bullet in flight.
pub struct NoolithBullet {
    bullet: RefCell<Bullet>,
    kept: Kept,
}

/// What a bullet did where it met a surface.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithImpact {
    /// the hit's power (for something alive or breakable)
    pub power: f32,
    /// pushed into the object
    pub impulse: f32,
    pub stopped: bool,
    /// it flew off in a new direction
    pub ricochet: bool,
    /// it went through
    pub pierced: bool,
    /// the material doesn't stop bullets at all (bushes)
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
    handle.as_ref().ok_or_else(|| "no bullet".to_string())
}

/// A bullet fired: a shot of the weapon's frame under the world's ballistics.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_new(
    shot: *const NoolithShot,
    ballistics: *const NoolithBallistics,
) -> *mut NoolithBullet {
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

/// # Safety
/// `bullet` is null or a handle not yet freed.
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_free(bullet: *mut NoolithBullet) {
    if !bullet.is_null() {
        drop(Box::from_raw(bullet));
    }
}

/// The bullet's flight over a frame: the stretch it covers, from and to (for the front end's
/// ray cast); false when it has stopped flying.
///
/// # Safety
/// As [`noolith_materials_load`]; `from` and `to` point at three floats each.
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_advance(
    handle: *const NoolithBullet,
    delta_seconds: f32,
    from: *mut f32,
    to: *mut f32,
) -> bool {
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

/// It has stopped (spent, too slow or too far).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_done(handle: *const NoolithBullet) -> bool {
    guard(true, || Ok(bullet(handle)?.bullet.borrow().done()))
}

/// Whether a bullet that reaches the player hits them (the difficulty's probability, the
/// weapon's, the shooter's factor, the distance to the player in metres).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_hits_actor(
    handle: *const NoolithBullet,
    actor_probability: f32,
    weapon_probability: f32,
    shooter_factor: f32,
    distance: f32,
) -> bool {
    guard(true, || {
        Ok(bullet(handle)?.bullet.borrow().hits_actor(
            actor_probability,
            weapon_probability,
            shooter_factor,
            distance,
        ))
    })
}

/// The bullet meets a surface (X-Ray space) of a game material (by index of `materials`; -1 or
/// a null `materials`: none): what it does there, and it flies on from there accordingly.
///
/// # Safety
/// As [`noolith_materials_load`]; `point` and `normal` point at three floats; `out` may be null.
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_hit_surface(
    handle: *const NoolithBullet,
    point: *const f32,
    normal: *const f32,
    materials: *const NoolithMaterials,
    material: i32,
    out: *mut NoolithImpact,
) -> bool {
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

/// The hit an impact makes on a bone (lower case; empty: the whole body). The bone's text lives
/// in the bullet until its next make_hit.
///
/// # Safety
/// As [`noolith_materials_load`]; `out` may be null.
#[no_mangle]
pub unsafe extern "C" fn noolith_bullet_make_hit(
    handle: *const NoolithBullet,
    impact: *const NoolithImpact,
    bone: NoolithStr,
    out: *mut NoolithHit,
) -> bool {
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

// ---- people and monsters ---------------------------------------------------------------

/// A person's or a monster's condition: health, wounds, immunities, the bones' armour.
pub struct NoolithCreature {
    condition: RefCell<EntityCondition>,
    body_material: Vec<u8>,
}

unsafe fn creature<'a>(handle: *const NoolithCreature) -> Result<&'a NoolithCreature, String> {
    handle.as_ref().ok_or_else(|| "no creature".to_string())
}

/// The condition of a section of the game's system.ltx (null if there is no such section): its
/// condition_sect, immunities, damage by bone, and bones_protection_sect.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_new(
    ini: *const NoolithIni,
    section: NoolithStr,
) -> *mut NoolithCreature {
    guard(std::ptr::null_mut(), || {
        let ini = &ini.as_ref().ok_or("no ini")?.ini;
        let s = noolith_data::text::lower(&section.game());
        if s.is_empty() || !ini.section_exist(&s) {
            return Ok(std::ptr::null_mut());
        }
        let mut condition = EntityCondition::default();
        condition.load(ini, &s);
        // What its body is to a bullet: stalkers are human; monsters by their build (X-Ray's
        // bones' materials).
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

/// # Safety
/// `creature` is null or a handle not yet freed.
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_free(creature: *mut NoolithCreature) {
    if !creature.is_null() {
        drop(Box::from_raw(creature));
    }
}

/// The game material of its body ("creatures\\human", "creatures\\medium").
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_body_material(
    handle: *const NoolithCreature,
) -> NoolithStr {
    guard(NoolithStr::EMPTY, || {
        Ok(NoolithStr::of(&creature(handle)?.body_material))
    })
}

/// A hit; true if it killed them.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_hit(
    handle: *const NoolithCreature,
    hit: *const NoolithHit,
) -> bool {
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

/// Its condition goes on by game seconds (wounds bleed, health comes back); true if that
/// killed them.
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_update(
    handle: *const NoolithCreature,
    game_seconds: f32,
) -> bool {
    guard(false, || {
        let mut c = creature(handle)?.condition.borrow_mut();
        if !c.alive() {
            return Ok(false);
        }
        c.update(game_seconds);
        Ok(!c.alive())
    })
}

/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_alive(handle: *const NoolithCreature) -> bool {
    guard(false, || Ok(creature(handle)?.condition.borrow().alive()))
}

/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_health(handle: *const NoolithCreature) -> f32 {
    guard(0.0, || Ok(creature(handle)?.condition.borrow().health))
}

/// Who hit them last (an object id; 0xFFFF: no one).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_last_hitter(handle: *const NoolithCreature) -> u32 {
    guard(0xFFFF, || {
        Ok(creature(handle)?.condition.borrow().last_hitter)
    })
}

/// Dead without a hit (a body the level starts with).
///
/// # Safety
/// As [`noolith_materials_load`].
#[no_mangle]
pub unsafe extern "C" fn noolith_creature_set_dead(handle: *const NoolithCreature) {
    guard((), || {
        creature(handle)?.condition.borrow_mut().health = 0.0;
        Ok(())
    })
}

/// The game's generator seeded (tests and tools that compare runs).
#[no_mangle]
pub extern "C" fn noolith_seed_random(seed: u32) {
    guard((), || {
        noolith_data::game::combat::seed_game_random(seed);
        Ok(())
    })
}
