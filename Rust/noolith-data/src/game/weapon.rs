//! Weapons as X-Ray's game fires them. The port of
//! `Converter/NoolithData/src/Game/Weapon.cpp` (OpenXRay xrGame: Weapon.cpp,
//! WeaponMagazined.cpp, WeaponFire.cpp, WeaponDispersion.cpp,
//! ShootingObject.cpp, WeaponAmmo.cpp's `CCartridge`, WeaponKnife.cpp,
//! EffectorShot.cpp's `CWeaponShotEffector`, fire_disp_controller.cpp and
//! Actor_Weapon.cpp, and the bullets of Level_Bullet_Manager.cpp with
//! Level_bullet_manager_firetrace.cpp).
//!
//! It has a weapon's parameters from its section, the cartridges, the state of
//! the weapon in someone's hands (fire modes, rate of fire, queues, misfires,
//! wear, the dispersion of each shot, the camera's recoil), and the bullets'
//! flight (gravity and air resistance, ricochets, going through materials, the
//! power left when they hit). The front end traces each stretch of a bullet's
//! flight against the world, and tells the bullet what it met.

use crate::cpp::{clamp_f32, f32_to_i32, max_f32, min_f32};
use crate::game::actor::ItemRef;
use crate::game::combat::{
    Difficulty, Hit, HitType, difficulty_name, hit_type_from_name, random_float, random_int,
};
use crate::game::items::ItemCatalogue;
use crate::game_materials::GameMaterial;
use crate::ini::{Ini, get_item, item_count};
use crate::text::{atof, strtol};
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::rc::{Rc, Weak};

const EPS: f32 = 1e-6;
const AIR_RESISTANCE_EPSILON: f32 = 0.1;

fn deg(d: f32) -> f32 {
    d * PI / 180.0
}

fn number(s: &str) -> f32 {
    atof(s) as f32
}

fn read_float(ini: &Ini, s: &str, line: &str, fallback: f32) -> f32 {
    ini.read_string(s, line).map_or(fallback, number)
}

fn read_bool(ini: &Ini, s: &str, line: &str, fallback: bool) -> bool {
    ini.read_string(s, line).map_or(fallback, Ini::is_bool)
}

fn read_vec3(ini: &Ini, s: &str, line: &str, out: &mut [f32; 3]) {
    if let Some(v) = ini.read_string(s, line) {
        for (i, o) in out.iter_mut().enumerate() {
            *o = number(&get_item(v, i as u32, ','));
        }
    }
}

fn read_text(ini: &Ini, s: &str, line: &str) -> String {
    ini.read_string(s, line).unwrap_or("").to_string()
}

/// Reads "0.31, 0.31, 0.31, 0.31" as master, veteran, stalker and novice
/// (`CShootingObject::LoadFireParams`). Missing ones repeat master.
fn hit_powers(list: &str) -> [f32; 4] {
    let n = item_count(list, ',');
    let master = if n > 0 {
        number(&get_item(list, 0, ','))
    } else {
        0.0
    };
    let mut out = [master; 4];
    if n > 1 {
        out[Difficulty::Veteran.index()] = number(&get_item(list, 1, ','));
    }
    if n > 2 {
        out[Difficulty::Stalker.index()] = number(&get_item(list, 2, ','));
    }
    if n > 3 {
        out[Difficulty::Novice.index()] = number(&get_item(list, 3, ','));
    }
    out
}

fn normalize(v: &mut [f32; 3]) {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > EPS {
        for x in v {
            *x /= l;
        }
    }
}

fn dot(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn distance(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    dot(&d, &d).sqrt()
}

/// `Fvector::generate_orthonormal_basis`: up and right.
fn orthonormal_basis(dir: &[f32; 3]) -> ([f32; 3], [f32; 3]) {
    let up = if dir[0].abs() >= dir[1].abs() {
        let inv = 1.0 / (dir[0] * dir[0] + dir[2] * dir[2]).sqrt();
        [-dir[2] * inv, 0.0, dir[0] * inv]
    } else {
        let inv = 1.0 / (dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        [0.0, dir[2] * inv, -dir[1] * inv]
    };
    let right = [
        dir[1] * up[2] - dir[2] * up[1],
        dir[2] * up[0] - dir[0] * up[2],
        dir[0] * up[1] - dir[1] * up[0],
    ];
    (up, right)
}

/// `_nrand`: a normally spread number (WeaponFire.cpp).
fn normal_random(sigma: f32) -> f32 {
    if sigma == 0.0 {
        return 0.0;
    }
    const ONE_OVER_SIGMA_EXP: f32 = 1.0 / 0.7975;
    let mut y;
    loop {
        y = -max_f32(random_float(0.0, 1.0), 1e-12).ln();
        if random_float(0.0, 1.0)
            .partial_cmp(&(-(y - 1.0) * (y - 1.0) * 0.5).exp())
            .is_none_or(Ordering::is_le)
        {
            break;
        }
    }
    (if random_int(2) != 0 { 1.0 } else { -1.0 }) * y * sigma * ONE_OVER_SIGMA_EXP
}

/// What was read from a config so far, by section. The C++ keeps these for the
/// life of the program under the config's address. Here an entry also remembers
/// which config it was read from, so that a new config at an old one's address
/// is read afresh.
struct PerConfig<T> {
    map: BTreeMap<(usize, String), (Weak<Ini>, T)>,
}

impl<T: Clone> PerConfig<T> {
    fn get(&mut self, ini: &Rc<Ini>, section: &str, read: impl FnOnce() -> T) -> T {
        let key = (Rc::as_ptr(ini) as usize, section.to_string());
        if let Some((from, known)) = self.map.get(&key)
            && from.upgrade().is_some_and(|from| Rc::ptr_eq(&from, ini))
        {
            return known.clone();
        }
        let value = read();
        self.map.insert(key, (Rc::downgrade(ini), value.clone()));
        value
    }
}

thread_local! {
    /// The cartridges read so far, per ini (`CCartridge::Load` is per item, and the
    /// parameters don't change).
    static CARTRIDGES: RefCell<PerConfig<Rc<CartridgeParams>>> = const { RefCell::new(PerConfig { map: BTreeMap::new() }) };
    static WEAPONS: RefCell<PerConfig<Option<Rc<WeaponParams>>>> = const { RefCell::new(PerConfig { map: BTreeMap::new() }) };
}

fn cartridge_of(ini: &Rc<Ini>, section: &str) -> Rc<CartridgeParams> {
    CARTRIDGES.with(|cache| {
        cache.borrow_mut().get(ini, section, || {
            let mut c = CartridgeParams::default();
            c.load(
                ini,
                section,
                read_float(ini, "bullet_manager", "air_resistance_k", 1.0),
            );
            Rc::new(c)
        })
    })
}

// ---- Parameters ----

/// `CCartridge`'s parameters (an ammo section).
#[derive(Clone, Debug, PartialEq)]
pub struct CartridgeParams {
    pub section: String,
    pub k_dist: f32,
    pub k_disp: f32,
    pub k_hit: f32,
    pub k_impulse: f32,
    pub k_ap: f32,
    pub k_air_res: f32,
    /// Shadow of Chernobyl's piercing.
    pub k_pierce: f32,
    pub buck_shot: i32,
    pub impair: f32,
    pub wallmark_size: f32,
    pub tracer_color: i32,
    pub tracer: bool,
    pub ricochet: bool,
    pub explosive: bool,
    pub magnetic_beam: bool,
    pub four_to_one_tracer: bool,
    /// `fake_grenade_name` on launcher ammo (`ammo_vog-25` -> `wpn_fake_missile`).
    pub fake_grenade_name: String,
}

impl Default for CartridgeParams {
    fn default() -> Self {
        CartridgeParams {
            section: String::new(),
            k_dist: 1.0,
            k_disp: 1.0,
            k_hit: 1.0,
            k_impulse: 1.0,
            k_ap: 0.0,
            k_air_res: 1.0,
            k_pierce: 1.0,
            buck_shot: 1,
            impair: 1.0,
            wallmark_size: 0.05,
            tracer_color: 0,
            tracer: false,
            ricochet: true,
            explosive: false,
            magnetic_beam: false,
            four_to_one_tracer: false,
            fake_grenade_name: String::new(),
        }
    }
}

impl CartridgeParams {
    /// Reads an ammo section. `default_air_res` is [bullet_manager]'s
    /// `air_resistance_k`, for sections without `k_air_resistance`.
    pub fn load(&mut self, ini: &Ini, s: &str, default_air_res: f32) {
        self.section = s.to_string();
        self.k_dist = read_float(ini, s, "k_dist", 1.0);
        self.k_disp = read_float(ini, s, "k_disp", 1.0);
        self.k_hit = read_float(ini, s, "k_hit", 1.0);
        self.k_impulse = read_float(ini, s, "k_impulse", 1.0);
        // Clear Sky on: `k_ap`. Shadow of Chernobyl: `k_pierce` (`k_ap` when there is
        // one).
        self.k_ap = read_float(ini, s, "k_ap", 0.0);
        self.k_pierce = read_float(ini, s, "k_pierce", 1.0);
        self.tracer_color = f32_to_i32(read_float(ini, s, "tracer_color_ID", 0.0));
        self.k_air_res = read_float(ini, s, "k_air_resistance", default_air_res);
        self.tracer = read_bool(ini, s, "tracer", false);
        self.buck_shot = f32_to_i32(read_float(ini, s, "buck_shot", 1.0)).max(1);
        self.impair = read_float(ini, s, "impair", 1.0);
        self.wallmark_size = read_float(ini, s, "wm_size", 0.05);
        self.ricochet = read_bool(ini, s, "allow_ricochet", true);
        self.magnetic_beam = read_bool(ini, s, "magnetic_beam_shot", false);
        self.four_to_one_tracer = read_bool(ini, s, "4to1_tracer", false);
        self.explosive = read_bool(ini, s, "explosive", false);
        self.fake_grenade_name = read_text(ini, s, "fake_grenade_name");
    }
}

/// [bullet_manager]: the world's ballistics.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallisticsConfig {
    pub gravity: f32,
    pub air_resistance_k: f32,
    pub min_bullet_speed: f32,
    pub collision_energy_min: f32,
    pub collision_energy_max: f32,
    pub hit_probability_max_dist: f32,
    pub tracer_width: f32,
    pub tracer_length_max: f32,
    pub tracer_length_min: f32,
    pub tracer_colors: [[f32; 3]; 6],
    /// `bullet_velocity_time_factor`.
    pub time_factor: f32,
    /// Shadow of Chernobyl's materials: shoot factors say how much of a bullet gets
    /// through (the bullet's pierce times it), where Clear Sky's and Call of
    /// Pripyat's are the armour piercing needed. The front end sets it for Shadow
    /// of Chernobyl's data.
    pub shadow_of_chernobyl: bool,
}

impl Default for BallisticsConfig {
    fn default() -> Self {
        BallisticsConfig {
            gravity: 9.81,
            air_resistance_k: 1.0,
            min_bullet_speed: 3.0,
            collision_energy_min: 0.8,
            collision_energy_max: 0.6,
            hit_probability_max_dist: 3.0,
            tracer_width: 0.08,
            tracer_length_max: 225.0,
            tracer_length_min: 0.0,
            tracer_colors: [
                [1.0, 0.72, 0.25],
                [1.0, 1.0, 1.0],
                [1.0, 0.25, 0.2],
                [0.3, 1.0, 0.35],
                [0.3, 0.55, 1.0],
                [0.9, 0.35, 1.0],
            ],
            time_factor: 1.0,
            shadow_of_chernobyl: false,
        }
    }
}

impl BallisticsConfig {
    /// Reads the ballistics. The section is "bullet_manager" in the games.
    pub fn load(&mut self, ini: &Ini, s: &str) {
        self.gravity = read_float(ini, s, "gravity_const", self.gravity);
        self.air_resistance_k = read_float(ini, s, "air_resistance_k", self.air_resistance_k);
        self.min_bullet_speed = read_float(ini, s, "min_bullet_speed", self.min_bullet_speed);
        self.collision_energy_min =
            read_float(ini, s, "collision_energy_min", self.collision_energy_min);
        self.collision_energy_max =
            read_float(ini, s, "collision_energy_max", self.collision_energy_max);
        self.hit_probability_max_dist = read_float(
            ini,
            s,
            "hit_probability_max_dist",
            self.hit_probability_max_dist,
        );
        self.tracer_width = read_float(ini, s, "tracer_width", self.tracer_width);
        self.tracer_length_max = read_float(ini, s, "tracer_length_max", self.tracer_length_max);
        self.tracer_length_min = read_float(ini, s, "tracer_length_min", self.tracer_length_min);
        self.time_factor = read_float(ini, s, "bullet_velocity_time_factor", self.time_factor);
        if ini.section_exist("tracers_color_table") {
            for (idx, rgb) in self.tracer_colors.iter_mut().enumerate() {
                read_vec3(ini, "tracers_color_table", &format!("color_{idx}"), rgb);
            }
        }
    }
}

/// `CameraRecoil`: how the view climbs and wanders while shooting (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraRecoil {
    pub dispersion: f32,
    pub dispersion_inc: f32,
    pub dispersion_frac: f32,
    pub max_angle_vert: f32,
    pub max_angle_horz: f32,
    pub step_angle_horz: f32,
    pub relax_speed: f32,
    pub relax_speed_ai: f32,
    pub return_mode: bool,
    pub stop_return: bool,
}

impl Default for CameraRecoil {
    fn default() -> Self {
        CameraRecoil {
            dispersion: 0.0,
            dispersion_inc: 0.0,
            dispersion_frac: 0.7,
            max_angle_vert: 0.0,
            max_angle_horz: 0.0,
            step_angle_horz: 0.0,
            relax_speed: 0.0,
            relax_speed_ai: 0.0,
            return_mode: true,
            stop_return: false,
        }
    }
}

/// A weapon sound line, such as "weapons\\ak74_draw, 0.5, 0.1": the file, its
/// volume and its delay in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponSound {
    pub file: String,
    pub volume: f32,
    pub delay: f32,
}

impl Default for WeaponSound {
    fn default() -> Self {
        WeaponSound {
            file: String::new(),
            volume: 1.0,
            delay: 0.0,
        }
    }
}

/// A scope the weapon has (`scope_status` 1: its own) or takes (2: an addon
/// item).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponScope {
    /// The addon's section ("" for a built-in scope).
    pub item: String,
    /// `scope_texture`: the picture over the screen when aiming ("" for none).
    pub texture: String,
    pub zoom_factor: f32,
}

/// A weapon's section, read once (`CWeapon::Load`, `CWeaponMagazined::Load`,
/// `CShootingObject::Load`, `CWeaponKnife::Load`).
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponParams {
    pub section: String,
    pub class_name: String,
    pub hud_section: String,
    pub knife: bool,
    pub magazined: bool,
    pub shotgun: bool,

    // Firing.
    /// The seconds between shots (60 / rpm).
    pub one_shot_time: f32,
    /// `rpm_mode_2` (two-shot bursts).
    pub mode_shot_time: f32,
    pub cycle_down: bool,
    /// 1 for single, 3 for a burst and -1 for automatic. Empty for one mode
    /// (automatic).
    pub fire_modes: Vec<i32>,
    pub preferred_fire_mode: i32,
    /// By `Difficulty`.
    pub hit_power: [f32; 4],
    pub hit_power_critical: [f32; 4],
    pub hit_impulse: f32,
    pub hit_type: HitType,
    pub fire_distance: f32,
    pub bullet_speed: f32,
    pub air_resistance_factor: f32,
    pub use_aim_bullet: bool,
    pub time_to_aim: f32,
    /// In radians.
    pub fire_dispersion_base: f32,
    pub condition_dispersion_factor: f32,
    pub crosshair_inertion: f32,
    pub base_dispersioned_bullets: i32,
    pub hit_probability: [f32; 4],

    // Wear and misfires.
    pub condition_shot_dec: f32,
    pub condition_queue_shot_dec: f32,
    pub misfire_old_formula: bool,
    pub misfire_probability: f32,
    pub misfire_condition_k: f32,
    pub misfire_start_condition: f32,
    pub misfire_end_condition: f32,
    pub misfire_start_probability: f32,
    pub misfire_end_probability: f32,

    // Recoil, and how the shooter's moving spreads the shots (PDM: the actor's
    // dispersion factors).
    pub recoil: CameraRecoil,
    pub zoom_recoil: CameraRecoil,
    pub pdm_base: f32,
    pub pdm_vel: f32,
    pub pdm_accel: f32,
    pub pdm_crouch: f32,
    pub pdm_crouch_no_acc: f32,

    // Magazine.
    pub mag_size: i32,
    pub ammo_classes: Vec<String>,
    pub has_tracers: bool,

    // The knife's second attack (`CWeaponKnife`).
    pub hit_power2: [f32; 4],
    pub hit_impulse2: f32,
    pub hit_type2: HitType,
    pub splash1_dist: f32,
    pub splash2_dist: f32,
    pub splash1_radius: f32,
    pub splash2_radius: f32,

    // Zoom.
    pub zoom_enabled: bool,
    pub zoom_rotate_time: f32,
    pub scope_zoom_factor: f32,
    pub ironsight_zoom_factor: f32,
    /// 0 for none, 1 permanent and 2 attachable.
    pub scope_status: i32,
    /// The silencer's and the grenade launcher's, the same way.
    pub silencer_status: i32,
    pub grenade_launcher_status: i32,
    pub scopes: Vec<WeaponScope>,
    pub silencer_name: String,
    pub grenade_launcher_name: String,
    pub grenade_classes: Vec<String>,
    pub grenade_vel: f32,
    pub grenade_flame_particles: String,
    pub fire_point2: [f32; 3],
    pub rocket_class: String,

    // What the front end shows and plays.
    /// "snd_shoot", "snd_empty", "snd_reload", "snd_draw", "snd_holster", ...
    pub sounds: BTreeMap<String, WeaponSound>,
    pub flame_particles: String,
    pub smoke_particles: String,
    pub shell_particles: String,
    pub shot_particles: String,
    /// Third person (the hud section has the first person ones).
    pub fire_point: [f32; 3],
    pub shell_point: [f32; 3],
    pub light_enabled: bool,
    pub light_color: [f32; 3],
    pub light_range: f32,
    pub light_var_color: f32,
    pub light_var_range: f32,
    pub light_time: f32,
}

impl Default for WeaponParams {
    fn default() -> Self {
        WeaponParams {
            section: String::new(),
            class_name: String::new(),
            hud_section: String::new(),
            knife: false,
            magazined: true,
            shotgun: false,
            one_shot_time: 0.1,
            mode_shot_time: 0.1,
            cycle_down: false,
            fire_modes: Vec::new(),
            preferred_fire_mode: -1,
            hit_power: [0.0; 4],
            hit_power_critical: [0.0; 4],
            hit_impulse: 0.0,
            hit_type: HitType::FireWound,
            fire_distance: 100.0,
            bullet_speed: 300.0,
            air_resistance_factor: 1.0,
            use_aim_bullet: false,
            time_to_aim: 0.0,
            fire_dispersion_base: 0.0,
            condition_dispersion_factor: 0.0,
            crosshair_inertion: 5.91,
            base_dispersioned_bullets: 0,
            hit_probability: [1.0; 4],
            condition_shot_dec: 0.0,
            condition_queue_shot_dec: 0.0,
            misfire_old_formula: false,
            misfire_probability: 0.0,
            misfire_condition_k: 1.0,
            misfire_start_condition: 0.95,
            misfire_end_condition: 0.0,
            misfire_start_probability: 0.0,
            misfire_end_probability: 0.0,
            recoil: CameraRecoil::default(),
            zoom_recoil: CameraRecoil::default(),
            pdm_base: 1.0,
            pdm_vel: 1.0,
            pdm_accel: 1.0,
            pdm_crouch: 1.0,
            pdm_crouch_no_acc: 1.0,
            mag_size: 0,
            ammo_classes: Vec::new(),
            has_tracers: true,
            hit_power2: [0.0; 4],
            hit_impulse2: 0.0,
            hit_type2: HitType::Wound,
            splash1_dist: 0.0,
            splash2_dist: 0.0,
            splash1_radius: 0.0,
            splash2_radius: 0.0,
            zoom_enabled: false,
            zoom_rotate_time: 0.25,
            scope_zoom_factor: 0.0,
            ironsight_zoom_factor: 50.0,
            scope_status: 0,
            silencer_status: 0,
            grenade_launcher_status: 0,
            scopes: Vec::new(),
            silencer_name: String::new(),
            grenade_launcher_name: String::new(),
            grenade_classes: Vec::new(),
            grenade_vel: 32.0,
            grenade_flame_particles: String::new(),
            fire_point2: [0.0; 3],
            rocket_class: String::new(),
            sounds: BTreeMap::new(),
            flame_particles: String::new(),
            smoke_particles: String::new(),
            shell_particles: String::new(),
            shot_particles: String::new(),
            fire_point: [0.0; 3],
            shell_point: [0.0; 3],
            light_enabled: true,
            light_color: [0.6, 0.5, 0.3],
            light_range: 5.0,
            light_var_color: 0.0,
            light_var_range: 0.0,
            light_time: 0.2,
        }
    }
}

impl WeaponParams {
    /// Returns the weapon of a section, read once per ini, or `None` when it has no
    /// rpm (it is not a weapon).
    pub fn get(ini: &Rc<Ini>, section: &str) -> Option<Rc<WeaponParams>> {
        WEAPONS.with(|cache| {
            cache.borrow_mut().get(ini, section, || {
                if ini.section_exist(section) && ini.line_exist(section, "rpm") {
                    let mut p = WeaponParams::default();
                    p.load(ini, section);
                    Some(Rc::new(p))
                } else {
                    None
                }
            })
        })
    }

    pub fn load(&mut self, ini: &Ini, s: &str) {
        self.section = s.to_string();
        if let Some(c) = ini.read_string(s, "class") {
            self.class_name = c.to_string();
        }
        if let Some(h) = ini.read_string(s, "hud") {
            self.hud_section = h.to_string();
        }
        self.knife = self.class_name == "WP_KNIFE";
        self.shotgun = self.class_name == "WP_BM16"
            || self.class_name == "WP_SHOTG"
            || self.class_name == "WP_ASHTG";
        self.magazined = !self.knife;

        self.load_shooting(ini, s);
        self.load_weapon(ini, s);
        self.load_scopes(ini, s);
        self.load_launcher(ini, s);
        self.load_aim(ini, s);
        self.load_recoil(ini, s);
        self.load_magazined(ini, s);
        if self.knife {
            self.load_knife(ini, s);
        }
        self.load_sounds(ini, s);
    }

    /// `CShootingObject::Load`: fire rate, dispersion, hit, bullet, particles and
    /// light.
    fn load_shooting(&mut self, ini: &Ini, s: &str) {
        let rpm = max_f32(read_float(ini, s, "rpm", 600.0), 1.0);
        self.one_shot_time = 60.0 / rpm;
        self.mode_shot_time = 60.0 / max_f32(read_float(ini, s, "rpm_mode_2", rpm), 1.0);
        self.cycle_down = read_bool(ini, s, "cycle_down", false);
        self.fire_dispersion_base = deg(read_float(ini, s, "fire_dispersion_base", 0.0));
        if let Some(hp) = ini.read_string(s, "hit_power") {
            self.hit_power = hit_powers(hp);
        }
        self.hit_power_critical = self.hit_power;
        if let Some(hpc) = ini.read_string(s, "hit_power_critical") {
            self.hit_power_critical = hit_powers(hpc);
        }
        self.hit_impulse = read_float(ini, s, "hit_impulse", 0.0);
        self.hit_type = match ini.read_string(s, "hit_type") {
            Some(ht) => hit_type_from_name(ht),
            None if self.knife => HitType::Wound,
            None => HitType::FireWound,
        };
        self.fire_distance = read_float(ini, s, "fire_distance", self.fire_distance);
        self.bullet_speed = read_float(ini, s, "bullet_speed", self.bullet_speed);
        self.use_aim_bullet = read_bool(ini, s, "use_aim_bullet", false);
        self.time_to_aim = read_float(ini, s, "time_to_aim", 0.0);
        self.air_resistance_factor = read_float(ini, s, "air_resistance_factor", 1.0);
        self.flame_particles = read_text(ini, s, "flame_particles");
        self.smoke_particles = read_text(ini, s, "smoke_particles");
        self.shell_particles = read_text(ini, s, "shell_particles");
        self.shot_particles = read_text(ini, s, "shot_particles");
        read_vec3(ini, s, "fire_point", &mut self.fire_point);
        read_vec3(ini, s, "shell_point", &mut self.shell_point);
        self.light_enabled = !read_bool(ini, s, "light_disabled", false);
        read_vec3(ini, s, "light_color", &mut self.light_color);
        self.light_range = read_float(ini, s, "light_range", self.light_range);
        self.light_var_color = read_float(ini, s, "light_var_color", 0.0);
        self.light_var_range = read_float(ini, s, "light_var_range", 0.0);
        self.light_time = read_float(ini, s, "light_time", self.light_time);
    }

    /// `CWeapon::Load`: magazine, ammo, misfires, condition and zoom.
    fn load_weapon(&mut self, ini: &Ini, s: &str) {
        self.mag_size = f32_to_i32(read_float(ini, s, "ammo_mag_size", 0.0));
        if let Some(ammo) = ini.read_string(s, "ammo_class") {
            for i in 0..item_count(ammo, ',') {
                self.ammo_classes.push(get_item(ammo, i, ','));
            }
        }
        self.condition_dispersion_factor =
            read_float(ini, s, "fire_dispersion_condition_factor", 0.0);
        if ini.line_exist(s, "misfire_start_condition")
            || ini.line_exist(s, "misfire_end_condition")
            || ini.line_exist(s, "misfire_start_prob")
            || ini.line_exist(s, "misfire_end_prob")
        {
            self.misfire_start_condition = read_float(ini, s, "misfire_start_condition", 0.0);
            self.misfire_end_condition = read_float(ini, s, "misfire_end_condition", 0.0);
            self.misfire_start_probability = read_float(ini, s, "misfire_start_prob", 0.0);
            self.misfire_end_probability = read_float(ini, s, "misfire_end_prob", 0.0);
        } else {
            self.misfire_old_formula = true;
            self.misfire_probability = read_float(ini, s, "misfire_probability", 0.0);
            self.misfire_condition_k = read_float(ini, s, "misfire_condition_k", 1.0);
            self.misfire_start_condition = 0.95;
            self.misfire_end_condition = 0.0;
            self.misfire_start_probability = self.misfire_probability;
            self.misfire_end_probability =
                (self.misfire_probability + self.misfire_condition_k) * 0.25;
        }
        self.condition_shot_dec = read_float(ini, s, "condition_shot_dec", 0.0);
        self.condition_queue_shot_dec =
            read_float(ini, s, "condition_queue_shot_dec", self.condition_shot_dec);
        self.zoom_enabled = read_bool(ini, s, "zoom_enabled", false);
        self.zoom_rotate_time = read_float(ini, s, "zoom_rotate_time", self.zoom_rotate_time);
        self.scope_zoom_factor = read_float(ini, s, "scope_zoom_factor", 0.0);
        self.ironsight_zoom_factor = read_float(ini, s, "ironsight_zoom_factor", 50.0);
        self.scope_status = f32_to_i32(read_float(ini, s, "scope_status", 0.0));
        self.silencer_status = f32_to_i32(read_float(ini, s, "silencer_status", 0.0));
        self.grenade_launcher_status =
            f32_to_i32(read_float(ini, s, "grenade_launcher_status", 0.0));
    }

    /// `CWeapon::Load` and `CWeaponMagazined::InitAddons`: a built-in scope's
    /// picture is the weapon's own, and an attachable one's picture and zoom are
    /// the addon item's (the scopes of `scopes_sect` in Call of Pripyat, or else
    /// the weapon's `scope_name`).
    fn load_scopes(&mut self, ini: &Ini, s: &str) {
        self.scopes.clear();
        if self.scope_status == 1 {
            self.scopes.push(WeaponScope {
                item: String::new(),
                texture: read_text(ini, s, "scope_texture"),
                zoom_factor: self.scope_zoom_factor,
            });
        } else if self.scope_status == 2 {
            let mut items: Vec<String> = Vec::new();
            if let Some(list) = ini.read_string(s, "scopes_sect") {
                for part in list.split(',') {
                    let part = part.trim_matches(|c| c == ' ' || c == '\t');
                    if !part.is_empty()
                        && let Some(name) = ini.read_string(part, "scope_name")
                    {
                        items.push(name.to_string());
                    }
                }
            } else if let Some(name) = ini.read_string(s, "scope_name") {
                items.push(name.to_string());
            }
            for item in items {
                let texture = read_text(ini, &item, "scope_texture");
                let zoom_factor = read_float(ini, &item, "scope_zoom_factor", 0.0);
                self.scopes.push(WeaponScope {
                    item,
                    texture,
                    zoom_factor,
                });
            }
        }
    }

    /// `CWeaponMagazinedWGrenade::Load` and `CRocketLauncher`: silencer and
    /// under-barrel / dedicated grenade launcher settings.
    fn load_launcher(&mut self, ini: &Ini, s: &str) {
        self.silencer_name = read_text(ini, s, "silencer_name");
        self.grenade_launcher_name = read_text(ini, s, "grenade_launcher_name");
        self.grenade_classes.clear();
        if let Some(grenades) = ini.read_string(s, "grenade_class") {
            for i in 0..item_count(grenades, ',') {
                let item = get_item(grenades, i, ',');
                if !item.is_empty() {
                    self.grenade_classes.push(item);
                }
            }
        }
        self.grenade_flame_particles = read_text(ini, s, "grenade_flame_particles");
        if self.grenade_flame_particles.is_empty() {
            self.grenade_flame_particles = self.flame_particles.clone();
        }
        self.fire_point2 = self.fire_point;
        read_vec3(ini, s, "fire_point2", &mut self.fire_point2);
        self.rocket_class = read_text(ini, s, "rocket_class");
        let own_vel = read_float(ini, s, "grenade_vel", 0.0);
        let addon_vel = if !self.grenade_launcher_name.is_empty() {
            read_float(ini, &self.grenade_launcher_name, "grenade_vel", 0.0)
        } else {
            0.0
        };
        let launch_vel = read_float(ini, s, "launch_speed", 0.0);
        self.grenade_vel = if own_vel > 0.0 {
            own_vel
        } else if addon_vel > 0.0 {
            addon_vel
        } else if launch_vel > 0.0 {
            launch_vel
        } else {
            32.0
        };
    }

    pub fn has_grenade_launcher(&self, addons: u8) -> bool {
        (self.grenade_launcher_status == 1
            || (self.grenade_launcher_status == 2 && addons & 2 != 0))
            && !self.grenade_classes.is_empty()
    }

    /// `CWeapon::Load`: tracers, crosshair inertia, the PDM dispersion factors and
    /// the hit probabilities per difficulty.
    fn load_aim(&mut self, ini: &Ini, s: &str) {
        self.has_tracers = read_bool(ini, s, "tracers", true);
        self.crosshair_inertion = read_float(ini, s, "crosshair_inertion", 5.91);
        self.pdm_base = read_float(ini, s, "PDM_disp_base", 1.0);
        self.pdm_vel = read_float(ini, s, "PDM_disp_vel_factor", 1.0);
        self.pdm_accel = read_float(ini, s, "PDM_disp_accel_factor", 1.0);
        self.pdm_crouch = read_float(ini, s, "PDM_disp_crouch", 1.0);
        self.pdm_crouch_no_acc = read_float(ini, s, "PDM_disp_crouch_no_acc", 1.0);
        for d in 0..4 {
            let name = Difficulty::from_index(d).map_or("", difficulty_name);
            self.hit_probability[d as usize] =
                read_float(ini, s, &format!("hit_probability_{name}"), 1.0);
        }
    }

    /// The camera recoil, and the recoil while zoomed (`CWeapon::Load` and
    /// `LoadFireParams`).
    fn load_recoil(&mut self, ini: &Ini, s: &str) {
        let mut r = self.recoil;
        r.return_mode = read_float(ini, s, "cam_return", 1.0) == 1.0;
        r.stop_return = read_float(ini, s, "cam_return_stop", 0.0) == 1.0;
        r.relax_speed = max_f32(deg(read_float(ini, s, "cam_relax_speed", 0.0)).abs(), 1e-4);
        r.relax_speed_ai = if ini.line_exist(s, "cam_relax_speed_ai") {
            max_f32(
                deg(read_float(ini, s, "cam_relax_speed_ai", 0.0)).abs(),
                1e-4,
            )
        } else {
            r.relax_speed
        };
        r.max_angle_vert = max_f32(deg(read_float(ini, s, "cam_max_angle", 0.0)).abs(), EPS);
        r.max_angle_horz = max_f32(
            deg(read_float(ini, s, "cam_max_angle_horz", 0.0)).abs(),
            EPS,
        );
        r.step_angle_horz = deg(read_float(ini, s, "cam_step_angle_horz", 0.0));
        r.dispersion_frac = read_float(ini, s, "cam_dispersion_frac", 0.7).abs();
        r.dispersion = deg(read_float(ini, s, "cam_dispersion", 0.0));
        r.dispersion_inc = deg(read_float(ini, s, "cam_dispersion_inc", 0.0));
        self.recoil = r;
        let mut z = r;
        let zoom_deg = |line: &str, v: &mut f32, absolute: bool| {
            if let Some(t) = ini.read_string(s, line) {
                *v = if absolute {
                    max_f32(deg(number(t)).abs(), EPS)
                } else {
                    deg(number(t))
                };
            }
        };
        zoom_deg("zoom_cam_relax_speed", &mut z.relax_speed, true);
        zoom_deg("zoom_cam_relax_speed_ai", &mut z.relax_speed_ai, true);
        zoom_deg("zoom_cam_max_angle", &mut z.max_angle_vert, true);
        zoom_deg("zoom_cam_max_angle_horz", &mut z.max_angle_horz, true);
        zoom_deg("zoom_cam_step_angle_horz", &mut z.step_angle_horz, false);
        if let Some(t) = ini.read_string(s, "zoom_cam_dispersion_frac") {
            z.dispersion_frac = number(t).abs();
        }
        zoom_deg("zoom_cam_dispersion", &mut z.dispersion, false);
        zoom_deg("zoom_cam_dispersion_inc", &mut z.dispersion_inc, false);
        self.zoom_recoil = z;
    }

    /// `CWeaponMagazined::Load`: dispersioned bullets and fire modes.
    fn load_magazined(&mut self, ini: &Ini, s: &str) {
        self.base_dispersioned_bullets =
            f32_to_i32(read_float(ini, s, "base_dispersioned_bullets_count", 0.0));
        if let Some(modes) = ini.read_string(s, "fire_modes") {
            for i in 0..item_count(modes, ',') {
                self.fire_modes.push(strtol(&get_item(modes, i, ',')).0);
            }
        }
        self.preferred_fire_mode = f32_to_i32(read_float(ini, s, "preffered_fire_mode", -1.0));
    }

    /// `CWeaponKnife::Load`: the second attack and the splash areas.
    fn load_knife(&mut self, ini: &Ini, s: &str) {
        self.hit_power2 = self.hit_power;
        if let Some(hp2) = ini.read_string(s, "hit_power_2") {
            self.hit_power2 = hit_powers(hp2);
        }
        self.hit_impulse2 = read_float(ini, s, "hit_impulse_2", self.hit_impulse);
        if let Some(ht2) = ini.read_string(s, "hit_type_2") {
            self.hit_type2 = hit_type_from_name(ht2);
        }
        let either = |a: &str, b: &str| read_float(ini, s, a, read_float(ini, s, b, 0.0));
        self.splash1_dist = either("splash1_dist", "spash1_dist");
        self.splash2_dist = either("splash2_dist", "spash2_dist");
        self.splash1_radius = either("splash1_radius", "spash1_radius");
        self.splash2_radius = either("splash2_radius", "spash2_radius");
    }

    /// The `snd_` lines: "file[, volume[, delay]]".
    fn load_sounds(&mut self, ini: &Ini, s: &str) {
        let Some(section) = ini.find_section(s) else {
            return;
        };
        let sounds = section.data.iter();
        for line in sounds.filter(|line| line.has_value && line.name.starts_with("snd_")) {
            let mut snd = WeaponSound {
                file: get_item(&line.value, 0, ','),
                ..WeaponSound::default()
            };
            if item_count(&line.value, ',') > 1 {
                snd.volume = number(&get_item(&line.value, 1, ','));
            }
            if item_count(&line.value, ',') > 2 {
                snd.delay = number(&get_item(&line.value, 2, ','));
            }
            if !snd.file.is_empty() {
                self.sounds.insert(line.name.clone(), snd);
            }
        }
    }

    pub fn sound(&self, name: &str) -> Option<&WeaponSound> {
        self.sounds.get(name)
    }

    /// Returns the scope in use by the item's addon flags
    /// (`CWeapon::IsScopeAttached`), or `None` for none.
    pub fn attached_scope(&self, addons: u8) -> Option<&WeaponScope> {
        if self.scope_status == 1 || (self.scope_status == 2 && addons & 1 != 0) {
            // X-Ray keeps which of `scopes_sect` is on, and the item has only the flag.
            return self.scopes.first();
        }
        None
    }

    /// `CWeapon::UpdateHUDAddonsVisibility`: the hud model's bones of the scope,
    /// the silencer and the grenade launcher, and whether each shows. A weapon's
    /// own addon (status 1) always does, one it takes (2) when the item has it on
    /// (its flags: 1 scope, 2 grenade launcher, 4 silencer), and one it can't
    /// have (0) never. The bones are "wpn_scope", "wpn_silencer" and
    /// "wpn_launcher", unless the weapon's hud section names its own
    /// (`scope_bone`, `silencer_bone`, `launcher_bone`, as OpenXRay reads them).
    ///
    /// The fourth is the grenade in the launcher ("grenade",
    /// `CWeaponMagazinedWGrenade::UpdateGrenadeVisibility`), which shows when one
    /// is loaded: never yet, as the launchers don't fire.
    pub fn hud_addon_bones(&self, ini: &Ini, addons: u8) -> [(String, bool); 4] {
        self.hud_addon_bones_with_grenade(ini, addons, false)
    }

    pub fn hud_addon_bones_with_grenade(
        &self,
        ini: &Ini,
        addons: u8,
        grenade_loaded: bool,
    ) -> [(String, bool); 4] {
        let shown = |status: i32, flag: u8| status == 1 || (status == 2 && addons & flag != 0);
        let bone = |key: &str, default: &str| {
            ini.read_string(&self.hud_section, key)
                .map_or(default, str::trim)
                .to_string()
        };
        [
            (bone("scope_bone", "wpn_scope"), shown(self.scope_status, 1)),
            (
                bone("silencer_bone", "wpn_silencer"),
                shown(self.silencer_status, 4),
            ),
            (
                bone("launcher_bone", "wpn_launcher"),
                shown(self.grenade_launcher_status, 2),
            ),
            (
                "grenade".to_string(),
                shown(self.grenade_launcher_status, 2) && grenade_loaded,
            ),
        ]
    }

    /// `CActor::currentFOV` while zoomed: the zoom factor x 0.75, in X-Ray's
    /// vertical degrees. The factor is the scope's when one is on
    /// (`CWeaponMagazined::InitAddons`), or else the weapon's `scope_zoom_factor`,
    /// or else the iron sight's.
    pub fn zoom_fov(&self, addons: u8) -> f32 {
        let factor = match self.attached_scope(addons) {
            Some(scope) if scope.zoom_factor > 0.0 => scope.zoom_factor,
            _ if self.scope_zoom_factor > 0.0 => self.scope_zoom_factor,
            _ => self.ironsight_zoom_factor,
        };
        factor * 0.75
    }

    /// `GetConditionMisfireProbability`.
    pub fn misfire_probability(&self, condition: f32) -> f32 {
        let mis = if self.misfire_old_formula {
            self.misfire_probability + (1.0 - condition).powf(3.0) * self.misfire_condition_k
        } else {
            if condition > self.misfire_start_condition {
                return 0.0;
            }
            if condition < self.misfire_end_condition {
                return self.misfire_end_probability;
            }
            let span = if self.misfire_start_condition == self.misfire_end_condition {
                self.misfire_start_condition
            } else {
                self.misfire_start_condition - self.misfire_end_condition
            };
            self.misfire_start_probability
                + (self.misfire_start_condition - condition)
                    * (self.misfire_end_probability - self.misfire_start_probability)
                    / span
        };
        clamp_f32(mis, 0.0, 0.99)
    }

    /// `GetConditionDispersionFactor`.
    pub fn condition_dispersion_factor(&self, condition: f32) -> f32 {
        1.0 + self.condition_dispersion_factor * (1.0 - condition)
    }
}

/// What the shooter is doing (`CEntity::SEntityState`), for the actor's
/// accuracy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShooterState {
    /// In m/s.
    pub velocity: f32,
    /// In rad/s.
    pub angular_velocity: f32,
    pub crouch: bool,
    /// Running (X-Ray's default pace).
    pub accelerated: bool,
    /// Zoomed.
    pub aiming: bool,
}

impl Default for ShooterState {
    fn default() -> Self {
        ShooterState {
            velocity: 0.0,
            angular_velocity: 0.0,
            crouch: false,
            accelerated: true,
            aiming: false,
        }
    }
}

/// The actor's dispersion parameters (`disp_base`, `disp_aim` and
/// `disp_*_factor` in the actor's section).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActorAccuracyParams {
    /// In radians.
    pub disp_base: f32,
    pub disp_aim: f32,
    pub disp_vel_factor: f32,
    pub disp_accel_factor: f32,
    pub disp_crouch_factor: f32,
    pub disp_crouch_no_accel_factor: f32,
}

impl ActorAccuracyParams {
    /// Reads the actor's dispersion. The section is "actor" in the games.
    pub fn load(&mut self, ini: &Ini, s: &str) {
        self.disp_base = deg(read_float(ini, s, "disp_base", 0.0));
        self.disp_aim = deg(read_float(ini, s, "disp_aim", 0.0));
        self.disp_vel_factor = read_float(ini, s, "disp_vel_factor", 0.0);
        self.disp_accel_factor = read_float(ini, s, "disp_accel_factor", 0.0);
        self.disp_crouch_factor = read_float(ini, s, "disp_crouch_factor", 0.0);
        self.disp_crouch_no_accel_factor = read_float(ini, s, "disp_crouch_no_acc_factor", 0.0);
    }
}

/// `CActor::GetWeaponAccuracy`: returns the spread the actor adds to the
/// weapon's (radians).
pub fn actor_accuracy(
    a: &ActorAccuracyParams,
    w: Option<&WeaponParams>,
    state: &ShooterState,
) -> f32 {
    const VEL_MAX: f32 = 10.0;
    const VEL_A_MAX: f32 = 10.0;
    if state.aiming {
        return a.disp_aim;
    }
    let mut d = a.disp_base * w.map_or(1.0, |w| w.pdm_base);
    let vel = w.map_or(1.0, |w| w.pdm_vel);
    d *= 1.0 + (state.angular_velocity / VEL_A_MAX) * a.disp_vel_factor * vel;
    d *= 1.0 + (state.velocity / VEL_MAX) * a.disp_vel_factor * vel;
    if state.accelerated || !state.crouch {
        d *= 1.0 + a.disp_accel_factor * w.map_or(1.0, |w| w.pdm_accel);
    }
    if state.crouch {
        d *= 1.0 + a.disp_crouch_factor * w.map_or(1.0, |w| w.pdm_crouch);
        if !state.accelerated {
            d *= 1.0 + a.disp_crouch_no_accel_factor * w.map_or(1.0, |w| w.pdm_crouch_no_acc);
        }
    }
    max_f32(d, 0.0)
}

/// `random_dir`: returns a direction within a cone of the dispersion (radians),
/// spread as X-Ray does (more near the middle).
pub fn random_direction(src: &[f32; 3], dispersion: f32) -> [f32; 3] {
    let sigma = dispersion / 3.0;
    let alpha = clamp_f32(normal_random(sigma), -dispersion, dispersion);
    let theta = random_float(0.0, PI);
    let r = alpha.tan();
    let (u, v) = orthonormal_basis(src);
    let su = r * theta.sin();
    let sv = r * theta.cos();
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        out[i] = src[i] + u[i] * su + v[i] * sv;
    }
    normalize(&mut out);
    out
}

// ---- ShotRecoil ----

/// `CWeaponShotEffector`: the camera's recoil (angles in radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShotRecoil {
    recoil: CameraRecoil,
    angle_vert: f32,
    angle_horz: f32,
    prev_vert: f32,
    prev_horz: f32,
    delta_vert: f32,
    delta_horz: f32,
    active: bool,
    single_shot: bool,
    shot_end: bool,
}

impl Default for ShotRecoil {
    fn default() -> Self {
        ShotRecoil {
            recoil: CameraRecoil::default(),
            angle_vert: 0.0,
            angle_horz: 0.0,
            prev_vert: 0.0,
            prev_horz: 0.0,
            delta_vert: 0.0,
            delta_horz: 0.0,
            active: false,
            single_shot: false,
            shot_end: true,
        }
    }
}

impl ShotRecoil {
    pub fn initialize(&mut self, recoil: &CameraRecoil) {
        self.recoil = *recoil;
        self.reset();
    }

    /// Sets the parameters only. Zooming in or out mid-queue keeps the angles.
    pub fn set_params(&mut self, recoil: &CameraRecoil) {
        self.recoil = *recoil;
    }

    pub fn reset(&mut self) {
        self.angle_vert = 0.0;
        self.angle_horz = 0.0;
        self.prev_vert = 0.0;
        self.prev_horz = 0.0;
        self.delta_vert = 0.0;
        self.delta_horz = 0.0;
        self.single_shot = false;
        self.active = false;
        self.shot_end = true;
    }

    /// A shot: `shot_number` counts from 1 in a queue, and `single` is set in
    /// single fire mode.
    pub fn shot(&mut self, shot_number: i32, single: bool) {
        let n = shot_number.wrapping_sub(1);
        if n <= 0 {
            // A new queue climbs from here. The view keeps where earlier shots took it.
            self.reset();
        }
        self.single_shot = single;
        let r = self.recoil;
        let angle = r.dispersion + r.dispersion_inc * n.max(0) as f32;
        self.angle_vert +=
            angle * (r.dispersion_frac + random_float(-1.0, 1.0) * (1.0 - r.dispersion_frac));
        self.angle_vert = clamp_f32(self.angle_vert, -r.max_angle_vert, r.max_angle_vert);
        if (self.angle_vert - r.max_angle_vert).abs() < EPS {
            self.angle_vert *= random_float(0.96, 1.04);
        }
        self.angle_horz +=
            (self.angle_vert / r.max_angle_vert) * random_float(-1.0, 1.0) * r.step_angle_horz;
        self.angle_horz = clamp_f32(self.angle_horz, -r.max_angle_horz, r.max_angle_horz);
        self.active = true;
        self.shot_end = false;
    }

    /// Runs a frame: relaxing back (when the weapon returns the view), and this
    /// frame's change.
    pub fn update(&mut self, dt: f32, shooting: bool) {
        if !shooting {
            self.shot_end = true;
        }
        if self.active && self.recoil.return_mode {
            // Relax: back to where the view was, horizontally in the same time as
            // vertically.
            let time_to_relax = self.angle_vert.abs() / self.recoil.relax_speed;
            let relax_horz = if time_to_relax < EPS {
                0.0
            } else {
                self.angle_horz.abs() / time_to_relax
            };
            self.angle_horz += (if self.angle_horz >= 0.0 { -1.0 } else { 1.0 }) * relax_horz * dt;
            if self.angle_vert >= 0.0 {
                self.angle_vert -= self.recoil.relax_speed * dt;
                if self.angle_vert < 0.0 {
                    self.angle_vert = 0.0;
                    self.active = false;
                }
            } else {
                self.angle_vert += self.recoil.relax_speed * dt;
                if self.angle_vert > 0.0 {
                    self.angle_vert = 0.0;
                    self.active = false;
                }
            }
        }
        if !self.recoil.return_mode && self.shot_end && !self.single_shot {
            self.active = false; // the view stays where the recoil took it
        }
        self.delta_vert = self.angle_vert - self.prev_vert;
        self.delta_horz = self.angle_horz - self.prev_horz;
        self.prev_vert = self.angle_vert;
        self.prev_horz = self.angle_horz;
    }

    /// Returns how far the view moved this frame (pitch up is positive).
    pub fn delta_pitch(&self) -> f32 {
        self.delta_vert
    }

    /// Returns how far the view moved this frame (yaw right is positive).
    pub fn delta_yaw(&self) -> f32 {
        self.delta_horz
    }

    pub fn pitch(&self) -> f32 {
        self.angle_vert
    }

    pub fn yaw(&self) -> f32 {
        self.angle_horz
    }

    pub fn active(&self) -> bool {
        self.active
    }
}

/// One bullet leaving the barrel (or a knife's blow): what the bullet flies
/// with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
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
    pub kind: HitType,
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

impl Default for Shot {
    fn default() -> Self {
        Shot {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
            speed: 0.0,
            power: 0.0,
            impulse: 0.0,
            max_distance: 0.0,
            armor_piercing: 0.0,
            pierce: 1.0,
            air_resistance: 0.0,
            kind: HitType::FireWound,
            tracer: false,
            ricochet: true,
            explosive: false,
            magnetic_beam: false,
            aim_bullet: false,
            wallmark_size: 0.05,
            tracer_color: 0,
            shot_number: 0,
            who: 0xFFFF,
            weapon: 0xFFFF,
        }
    }
}

// ---- Weapon ----

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeaponState {
    #[default]
    Idle,
    Fire,
    /// The knife's second attack.
    Fire2,
    /// Jammed until reloaded.
    Misfire,
    /// Nothing in the magazine (an empty click).
    Empty,
}

/// A grenade or rocket launched by a weapon (`CWeaponMagazinedWGrenade`,
/// `CWeaponRG6`, `CWeaponRPG7`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchedGrenade {
    pub missile_section: String,
    pub ammo_section: String,
    pub origin: [f32; 3],
    pub velocity: [f32; 3],
    pub who: u32,
    pub weapon: u32,
}

/// What a frame did, for the front end (sounds, flashes, shells, the hands'
/// motions).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponFrame {
    pub shots: Vec<Shot>,
    pub launched_grenades: Vec<LaunchedGrenade>,
    /// `snd_shoot`, once per shot fired this frame (`shot_count`).
    pub shot_sound: bool,
    pub shot_count: i32,
    pub gl_shot_count: i32,
    pub switched_gl: bool,
    /// `snd_empty`.
    pub empty_click: bool,
    /// True when it jammed this frame.
    pub misfire: bool,
    pub magazine_empty: bool,
    /// True when the magazine ran out with ammo to load (`switch2_Empty`'s
    /// `TryReload`).
    pub want_reload: bool,
    pub fire_mode_changed: bool,
    /// True when the knife started a swing (the hands play it now, and the blow
    /// lands later).
    pub swing: bool,
    /// ... its second attack.
    pub swing_second: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireContext {
    /// The shooter's eye (for the actor, the camera).
    pub origin: [f32; 3],
    pub direction: [f32; 3],
    /// In radians (`actor_accuracy`, or an NPC's).
    pub owner_accuracy: f32,
    pub difficulty: Difficulty,
    /// True when the actor's shots use the difficulty's hit power.
    pub actor: bool,
    /// True when the hands aren't drawing, holstering or reloading.
    pub ready: bool,
    /// The seconds since the game started (aim bullets).
    pub time: f32,
    pub who: u32,
    pub weapon_id: u32,
}

impl FireContext {
    /// The difficulty whose hit power the shots use: the game's for the actor's,
    /// and master's for everyone else's.
    fn hit_power_index(&self) -> usize {
        if self.actor {
            self.difficulty
        } else {
            Difficulty::Master
        }
        .index()
    }
}

/// A shot's line and its blow (`CWeapon::FireTrace`'s arguments).
#[derive(Clone, Copy)]
struct Trace {
    origin: [f32; 3],
    direction: [f32; 3],
    kind: HitType,
    power: f32,
    impulse: f32,
}

impl Trace {
    /// A shot along a line with the weapon's main blow.
    fn aimed(
        params: &WeaponParams,
        origin: [f32; 3],
        direction: [f32; 3],
        difficulty: usize,
    ) -> Trace {
        Trace {
            origin,
            direction,
            kind: params.hit_type,
            power: params.hit_power[difficulty],
            impulse: params.hit_impulse,
        }
    }
}

impl Default for FireContext {
    fn default() -> Self {
        FireContext {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
            owner_accuracy: 0.0,
            difficulty: Difficulty::Stalker,
            actor: true,
            ready: true,
            time: 0.0,
            who: 0xFFFF,
            weapon_id: 0xFFFF,
        }
    }
}

/// The weapon in someone's hands (`CWeaponMagazined`'s states, `CWeaponKnife`'s
/// attacks): the trigger, fire modes, the rate of fire, queues, misfires and
/// wear, the dispersion of each shot, and the camera's recoil. The magazine is
/// the item's (`ammo`, `ammo_type`, `condition`).
pub struct Weapon {
    item: Option<ItemRef>,
    params: Option<Rc<WeaponParams>>,
    catalogue: Option<Rc<ItemCatalogue>>,
    state: WeaponState,
    trigger_down: bool,
    trigger2_down: bool,
    /// A press in single or burst mode fires, even if released at once.
    single_shot_pending: bool,
    stopped_after_queue: bool,
    zoomed: bool,
    fire_mode_index: i32,
    queue_size: i32,
    shot_num: i32,
    shot_timer: f32,
    last_shot_time: f32,
    start_origin: [f32; 3],
    start_dir: [f32; 3],
    recoil: ShotRecoil,
    disp_start: f32,
    disp_end: f32,
    disp_time: f32,
    disp_duration: f32,
    current_disp: f32,
    /// The knife's blow lands a little after the swing starts.
    knife_strike_in: f32,
    knife_second: bool,
    gl_switch_pending: bool,
}

impl Default for Weapon {
    fn default() -> Self {
        Weapon {
            item: None,
            params: None,
            catalogue: None,
            state: WeaponState::Idle,
            trigger_down: false,
            trigger2_down: false,
            single_shot_pending: false,
            stopped_after_queue: false,
            zoomed: false,
            fire_mode_index: 0,
            queue_size: -1,
            shot_num: 0,
            shot_timer: 0.0,
            last_shot_time: -1000.0,
            start_origin: [0.0; 3],
            start_dir: [0.0, 0.0, 1.0],
            recoil: ShotRecoil::default(),
            disp_start: 0.0,
            disp_end: 0.0,
            disp_time: 0.0,
            disp_duration: 0.0,
            current_disp: 0.0,
            knife_strike_in: -1.0,
            knife_second: false,
            gl_switch_pending: false,
        }
    }
}

fn same<T>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

impl Weapon {
    /// Binds the item taken in hand (`None` for none).
    pub fn bind(
        &mut self,
        item: Option<ItemRef>,
        params: Option<Rc<WeaponParams>>,
        catalogue: Option<Rc<ItemCatalogue>>,
    ) {
        if same(&item, &self.item) && same(&params, &self.params) {
            return;
        }
        self.item = item;
        self.params = params;
        self.catalogue = catalogue;
        self.state = WeaponState::Idle;
        self.trigger_down = false;
        self.trigger2_down = false;
        self.single_shot_pending = false;
        self.stopped_after_queue = false;
        self.zoomed = false;
        self.shot_num = 0;
        self.shot_timer = 0.0;
        self.knife_strike_in = -1.0;
        self.gl_switch_pending = false;
        self.fire_mode_index = 0;
        self.queue_size = -1;
        if let Some(params) = &self.params {
            if !params.fire_modes.is_empty() {
                // `m_iCurFireMode = ModesCount - 1`, unless a preferred mode is set.
                self.fire_mode_index = params.fire_modes.len() as i32 - 1;
                if params.preferred_fire_mode >= 0 {
                    for (i, mode) in params.fire_modes.iter().enumerate() {
                        if *mode == params.preferred_fire_mode {
                            self.fire_mode_index = i as i32;
                        }
                    }
                }
                self.queue_size = params.fire_modes[self.fire_mode_index as usize];
            } else {
                self.queue_size = if params.knife { 1 } else { -1 };
            }
            self.recoil.initialize(&params.recoil);
        }
    }

    pub fn bound_item(&self) -> Option<&ItemRef> {
        self.item.as_ref()
    }

    pub fn params(&self) -> Option<&Rc<WeaponParams>> {
        self.params.as_ref()
    }

    /// Returns the queue size: 1 for single, 3 for a burst and -1 for automatic.
    pub fn fire_mode(&self) -> i32 {
        self.queue_size
    }

    /// kWPN_FIREMODE_NEXT.
    pub fn next_fire_mode(&mut self) -> bool {
        let Some(params) = &self.params else {
            return false;
        };
        if params.fire_modes.len() < 2 || self.state != WeaponState::Idle {
            return false;
        }
        self.fire_mode_index = (self.fire_mode_index + 1) % params.fire_modes.len() as i32;
        self.queue_size = params.fire_modes[self.fire_mode_index as usize];
        true
    }

    /// kWPN_FIREMODE_PREV.
    pub fn prev_fire_mode(&mut self) -> bool {
        let Some(params) = &self.params else {
            return false;
        };
        if params.fire_modes.len() < 2 || self.state != WeaponState::Idle {
            return false;
        }
        let n = params.fire_modes.len() as i32;
        self.fire_mode_index = (self.fire_mode_index - 1 + n) % n;
        self.queue_size = params.fire_modes[self.fire_mode_index as usize];
        true
    }

    /// kWPN_FIRE down or up (`FireStart`, `FireEnd`).
    pub fn set_trigger(&mut self, down: bool) {
        if down && !self.trigger_down {
            // `FireStart`: a fresh queue.
            self.single_shot_pending = true;
            self.stopped_after_queue = false;
        }
        if !down {
            self.stopped_after_queue = false;
        }
        self.trigger_down = down;
    }

    /// The knife's second attack (kWPN_ZOOM on a knife).
    pub fn set_trigger2(&mut self, down: bool) {
        if down && !self.trigger2_down {
            self.single_shot_pending = true;
        }
        self.trigger2_down = down;
    }

    pub fn trigger_down(&self) -> bool {
        self.trigger_down
    }

    /// Zoom (aiming): the zoom recoil is used.
    pub fn set_zoomed(&mut self, z: bool) {
        self.zoomed = z && self.params.as_ref().is_some_and(|p| p.zoom_enabled);
    }

    pub fn zoomed(&self) -> bool {
        self.zoomed
    }

    /// True when an under-barrel grenade launcher is attached and switched on.
    pub fn gl_mode(&self) -> bool {
        let (Some(params), Some(item)) = (&self.params, &self.item) else {
            return false;
        };
        let item = item.borrow();
        item.gl_mode && params.has_grenade_launcher(item.addons)
    }

    /// `CWeaponMagazinedWGrenade::PerformSwitchGL` (`kWPN_FUNC`).
    pub fn toggle_gl_mode(&mut self) -> bool {
        let (Some(params), Some(item)) = (&self.params, &self.item) else {
            return false;
        };
        if self.state != WeaponState::Idle && self.state != WeaponState::Misfire {
            return false;
        }
        let mut i = item.borrow_mut();
        if !params.has_grenade_launcher(i.addons) {
            i.gl_mode = false;
            return false;
        }
        i.gl_mode = !i.gl_mode;
        drop(i);
        self.zoomed = false;
        self.trigger_down = false;
        self.single_shot_pending = false;
        self.gl_switch_pending = true;
        true
    }

    /// A misfire clears with a reload. The front end's reload calls this when it's
    /// done.
    pub fn clear_misfire(&mut self) {
        if self.state == WeaponState::Misfire {
            self.state = WeaponState::Idle;
        }
    }

    pub fn state(&self) -> WeaponState {
        self.state
    }

    pub fn is_misfire(&self) -> bool {
        self.state == WeaponState::Misfire
    }

    /// Returns the dispersion now (radians): the weapon's (cartridge, condition)
    /// and the owner's, smoothed as the crosshair is.
    pub fn current_dispersion(&self) -> f32 {
        self.current_disp
    }

    pub fn recoil(&mut self) -> &mut ShotRecoil {
        &mut self.recoil
    }

    pub fn shots_fired(&self) -> i32 {
        self.shot_num
    }

    /// Returns the loaded cartridge, by the item's ammo type.
    fn cartridge(&self, ammo_type: i32) -> Option<Rc<CartridgeParams>> {
        let params = self.params.as_ref()?;
        self.item.as_ref()?;
        if params.ammo_classes.is_empty() {
            return None;
        }
        let ini = self.catalogue.as_ref()?.ini()?;
        let kind = ammo_type.clamp(0, params.ammo_classes.len() as i32 - 1);
        Some(cartridge_of(ini, &params.ammo_classes[kind as usize]))
    }

    fn dispersion_of(&self, ammo_type: i32, condition: f32, owner_accuracy: f32) -> f32 {
        let Some(params) = &self.params else {
            return owner_accuracy;
        };
        let k = self.cartridge(ammo_type).map_or(1.0, |c| c.k_disp);
        params.fire_dispersion_base * k * params.condition_dispersion_factor(condition)
            + owner_accuracy
    }

    /// `GetFireDispersion`: without smoothing.
    pub fn fire_dispersion(&self, owner_accuracy: f32) -> f32 {
        let (ammo_type, condition) = self.item.as_ref().map_or((0, 1.0), |item| {
            let item = item.borrow();
            (item.ammo_type, item.condition)
        });
        self.dispersion_of(ammo_type, condition, owner_accuracy)
    }

    fn update_dispersion(&mut self, dt: f32, target: f32) {
        // `CFireDispertionController`: the crosshair moves to the new spread at the
        // weapon's inertia.
        if (target - self.disp_end).abs() > 1e-5 {
            self.disp_start = if self.disp_start == 0.0 {
                target
            } else {
                self.current_disp
            };
            self.disp_end = target;
            self.disp_time = 0.0;
            self.disp_duration = self.params.as_ref().map_or(5.91, |p| p.crosshair_inertion)
                * (self.disp_end - self.disp_start).abs();
        }
        self.disp_time += dt;
        if self.disp_duration <= 0.0 || self.disp_time >= self.disp_duration {
            self.current_disp = self.disp_end;
        } else {
            self.current_disp = self.disp_start
                + (self.disp_end - self.disp_start) * (self.disp_time / self.disp_duration);
        }
    }

    /// One shot (`CWeapon::FireTrace`): its pellets, and the wear on the weapon.
    fn fire_one(
        &mut self,
        params: &WeaponParams,
        item: &mut crate::game::actor::Item,
        ctx: &FireContext,
        trace: &Trace,
        frame: &mut WeaponFrame,
    ) {
        let c = if params.knife {
            None
        } else {
            self.cartridge(item.ammo_type)
        };
        let c = c.as_deref();
        let dispersion = if params.knife { 0.0 } else { self.current_disp };
        let pellets = c.map_or(1, |c| c.buck_shot);
        // `FireBullet`: the aim bullet (the first after a pause, for weapons that have
        // one).
        let aim_bullet = params.use_aim_bullet
            && (self.last_shot_time < -999.0
                || ctx.time - self.last_shot_time >= params.time_to_aim);
        self.last_shot_time = ctx.time;
        let missile_sect = c
            .map(|c| c.fake_grenade_name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(params.rocket_class.as_str());
        if !missile_sect.is_empty() && !params.knife {
            let dir = random_direction(&trace.direction, dispersion);
            let ammo_sec = c.map_or_else(String::new, |c| c.section.clone());
            frame.launched_grenades.push(LaunchedGrenade {
                missile_section: missile_sect.to_string(),
                ammo_section: ammo_sec,
                origin: trace.origin,
                velocity: dir.map(|d| d * params.grenade_vel),
                who: ctx.who,
                weapon: ctx.weapon_id,
            });
        } else {
            for _ in 0..pellets {
                frame.shots.push(Shot {
                    origin: trace.origin,
                    direction: random_direction(&trace.direction, dispersion),
                    speed: params.bullet_speed,
                    power: trace.power * c.map_or(1.0, |c| c.k_hit),
                    impulse: trace.impulse * c.map_or(1.0, |c| c.k_impulse),
                    max_distance: params.fire_distance * c.map_or(1.0, |c| c.k_dist),
                    armor_piercing: c.map_or(1e-4, |c| c.k_ap),
                    pierce: c.map_or(1.0, |c| c.k_pierce),
                    air_resistance: c.map_or(1.0, |c| c.k_air_res) * params.air_resistance_factor,
                    kind: trace.kind,
                    tracer: c.is_some_and(|c| {
                        c.tracer
                            && params.has_tracers
                            && (!c.four_to_one_tracer || self.shot_num % 5 == 0)
                    }),
                    ricochet: c.is_some_and(|c| c.ricochet),
                    explosive: c.is_some_and(|c| c.explosive),
                    magnetic_beam: c.is_some_and(|c| c.magnetic_beam),
                    aim_bullet,
                    wallmark_size: c.map_or(0.05, |c| c.wallmark_size),
                    tracer_color: c.map_or(0, |c| c.tracer_color),
                    shot_number: self.shot_num,
                    who: ctx.who,
                    weapon: ctx.weapon_id,
                });
            }
        }
        // `ChangeCondition(-deterioration * impair)`: queue shots wear the weapon a
        // little more.
        if !params.knife {
            let dec = if self.shot_num > 1 {
                params.condition_queue_shot_dec
            } else {
                params.condition_shot_dec
            };
            item.condition =
                clamp_f32(item.condition - dec * c.map_or(1.0, |c| c.impair), 0.0, 1.0);
        }
        frame.shot_sound = true;
        frame.shot_count += 1;
    }

    /// Runs a frame (`dt` seconds): shots fired, sounds and the recoil.
    pub fn update(&mut self, dt: f32, ctx: &FireContext) -> WeaponFrame {
        let mut frame = WeaponFrame::default();
        let (Some(params), Some(item)) = (self.params.clone(), self.item.clone()) else {
            return frame;
        };
        let params = &*params;
        let mut item = item.borrow_mut();
        let item = &mut *item;
        if self.gl_switch_pending {
            self.gl_switch_pending = false;
            frame.switched_gl = true;
        }
        if item.gl_mode && !params.has_grenade_launcher(item.addons) {
            item.gl_mode = false;
        }

        let target = self.dispersion_of(item.ammo_type, item.condition, ctx.owner_accuracy);
        self.update_dispersion(dt, target);
        self.recoil.set_params(if self.zoomed {
            &params.zoom_recoil
        } else {
            &params.recoil
        });

        if params.knife {
            self.update_knife(dt, params, item, ctx, &mut frame);
        } else if item.gl_mode {
            let shooting = self.update_grenade_launcher(dt, params, item, ctx, &mut frame);
            self.recoil.update(dt, shooting);
        } else {
            let shooting = self.update_gun(dt, params, item, ctx, &mut frame);
            self.recoil.update(dt, shooting);
        }
        frame
    }

    fn update_grenade_launcher(
        &mut self,
        dt: f32,
        params: &WeaponParams,
        item: &mut crate::game::actor::Item,
        ctx: &FireContext,
        frame: &mut WeaponFrame,
    ) -> bool {
        if self.shot_timer > 0.0 {
            self.shot_timer -= dt;
        }
        if !self.single_shot_pending || !ctx.ready {
            if self.state == WeaponState::Fire && self.shot_timer <= 0.0 {
                self.state = WeaponState::Idle;
            }
            self.single_shot_pending = self.single_shot_pending && ctx.ready;
            return false;
        }
        if self.shot_timer > 0.0 {
            return false;
        }
        self.single_shot_pending = false;
        if item.grenade_ammo <= 0 {
            frame.empty_click = true;
            frame.want_reload = true;
            self.state = WeaponState::Idle;
            return false;
        }
        item.grenade_ammo -= 1;
        self.state = WeaponState::Fire;
        self.shot_timer = params.one_shot_time.max(0.5);
        let g_idx = item
            .grenade_type
            .clamp(0, params.grenade_classes.len() as i32 - 1) as usize;
        let ammo_sec = params.grenade_classes[g_idx].clone();
        let missile_sec = self
            .catalogue
            .as_ref()
            .and_then(|cat| cat.ini())
            .map(|ini| cartridge_of(ini, &ammo_sec))
            .map(|c| c.fake_grenade_name.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "wpn_fake_missile".to_string());
        frame.launched_grenades.push(LaunchedGrenade {
            missile_section: missile_sec,
            ammo_section: ammo_sec,
            origin: ctx.origin,
            velocity: ctx.direction.map(|d| d * params.grenade_vel),
            who: ctx.who,
            weapon: ctx.weapon_id,
        });
        frame.gl_shot_count += 1;
        self.recoil.shot(1, true);
        if item.grenade_ammo <= 0 {
            frame.magazine_empty = true;
            frame.want_reload = true;
        }
        true
    }

    /// The knife's frame: an attack is a swing, and its blow lands a little after
    /// it starts.
    fn update_knife(
        &mut self,
        dt: f32,
        params: &WeaponParams,
        item: &mut crate::game::actor::Item,
        ctx: &FireContext,
        frame: &mut WeaponFrame,
    ) {
        if self.knife_strike_in >= 0.0 {
            self.knife_strike_in -= dt;
            if self.knife_strike_in < 0.0 {
                self.shot_num = self.shot_num.wrapping_add(1);
                let difficulty = ctx.hit_power_index();
                let trace = if self.knife_second {
                    Trace {
                        origin: ctx.origin,
                        direction: ctx.direction,
                        kind: params.hit_type2,
                        power: params.hit_power2[difficulty],
                        impulse: params.hit_impulse2,
                    }
                } else {
                    Trace::aimed(params, ctx.origin, ctx.direction, difficulty)
                };
                self.fire_one(params, item, ctx, &trace, frame);
                self.state = WeaponState::Idle;
            }
            return;
        }
        self.shot_timer -= dt;
        if ctx.ready
            && self.shot_timer <= 0.0
            && (self.trigger_down || self.trigger2_down || self.single_shot_pending)
        {
            self.knife_second = self.trigger2_down && !self.trigger_down;
            self.state = if self.knife_second {
                WeaponState::Fire2
            } else {
                WeaponState::Fire
            };
            self.knife_strike_in = 0.2;
            self.shot_timer = params.one_shot_time;
            self.single_shot_pending = false;
            frame.swing = true;
            frame.swing_second = self.knife_second;
        }
    }

    /// A gun's frame. True while it's shooting (for the recoil).
    fn update_gun(
        &mut self,
        dt: f32,
        params: &WeaponParams,
        item: &mut crate::game::actor::Item,
        ctx: &FireContext,
        frame: &mut WeaponFrame,
    ) -> bool {
        if self.shot_timer > 0.0 {
            self.shot_timer -= dt;
        }
        let firing = (self.trigger_down || self.single_shot_pending) && !self.stopped_after_queue;

        if self.state == WeaponState::Misfire {
            if self.trigger_down && self.single_shot_pending {
                frame.empty_click = true; // a jammed weapon clicks
                self.single_shot_pending = false;
            }
            return false;
        }

        if !firing || !ctx.ready {
            if self.state == WeaponState::Fire && self.shot_timer <= 0.0 {
                // `StopShooting`: the queue is over.
                self.state = WeaponState::Idle;
                self.shot_num = 0;
            }
            self.single_shot_pending = self.single_shot_pending && ctx.ready;
            return false;
        }

        if item.ammo <= 0 {
            // `OnMagazineEmpty`: idle and a click, and a reload if there's ammo for it.
            if self.single_shot_pending {
                frame.empty_click = true;
                frame.want_reload = true;
                self.single_shot_pending = false;
            }
            self.state = WeaponState::Idle;
            self.shot_num = 0;
            return false;
        }

        if self.state != WeaponState::Fire {
            self.state = WeaponState::Fire;
            self.shot_num = 0;
            self.start_origin = ctx.origin;
            self.start_dir = ctx.direction;
        }

        if !self.fire_queue(params, item, ctx, frame) {
            return false;
        }
        if self.queue_size > 0 && self.shot_num >= self.queue_size {
            self.stopped_after_queue = true;
        }
        if item.ammo <= 0 {
            frame.magazine_empty = true;
            frame.want_reload = true;
        }
        if self.shot_timer < 0.0 {
            self.shot_timer = 0.0;
        }
        true
    }

    /// `state_Fire`: as many shots as the rate of fire allows this frame, up to the
    /// queue's size. False when the weapon jams.
    fn fire_queue(
        &mut self,
        params: &WeaponParams,
        item: &mut crate::game::actor::Item,
        ctx: &FireContext,
        frame: &mut WeaponFrame,
    ) -> bool {
        let difficulty = ctx.hit_power_index();
        while item.ammo > 0
            && self.shot_timer <= 0.0
            && (self.queue_size < 0 || self.shot_num < self.queue_size)
        {
            if random_float(0.0, 1.0) < params.misfire_probability(item.condition) {
                self.state = WeaponState::Misfire;
                frame.misfire = true;
                self.single_shot_pending = false;
                self.shot_num = 0;
                return false;
            }
            self.single_shot_pending = false;
            let mode_two = self.queue_size == 2 || (params.cycle_down && self.shot_num <= 1);
            self.shot_timer += if mode_two {
                params.mode_shot_time
            } else {
                params.one_shot_time
            };
            self.shot_num = self.shot_num.wrapping_add(1);
            // The first `base_dispersioned_bullets_count` shots go where the queue started.
            let trace = if self.shot_num <= params.base_dispersioned_bullets {
                Trace::aimed(params, self.start_origin, self.start_dir, difficulty)
            } else {
                Trace::aimed(params, ctx.origin, ctx.direction, difficulty)
            };
            self.fire_one(params, item, ctx, &trace, frame);
            self.recoil.shot(self.shot_num, self.queue_size == 1);
            item.ammo -= 1;
        }
        true
    }
}

// ---- Bullet ----

/// What a hit on a surface did (`CBulletManager::ObjectHit`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Impact {
    /// The hit's power (for something alive or breakable).
    pub power: f32,
    /// Pushed into the object.
    pub impulse: f32,
    /// True when it stays there.
    pub stopped: bool,
    /// True when it flew off in a new direction.
    pub ricochet: bool,
    /// True when it went through.
    pub pierced: bool,
    /// True when the material doesn't stop bullets at all (bushes).
    pub passed: bool,
}

/// One bullet in flight (`SBullet` + `CBulletManager`): its trajectory under
/// gravity and air resistance, and what happens when it meets something. The
/// front end calls `advance` each frame and traces the stretch it gives. On a
/// hit it calls `hit_surface` (anything it can go through or bounce off) and,
/// for something alive, `make_hit`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bullet {
    shot: Shot,
    config: BallisticsConfig,
    start_position: [f32; 3],
    start_velocity: [f32; 3],
    position: [f32; 3],
    direction: [f32; 3],
    speed: f32,
    max_speed: f32,
    power: f32,
    impulse: f32,
    armor_piercing: f32,
    air_resistance: f32,
    /// Since the last restart.
    time: f32,
    fly_distance: f32,
    done: bool,
    ricochet_allowed: bool,
    ricochet_was: bool,
    density_mode: bool,
    density: f32,
    density_start: [f32; 3],
}

impl Bullet {
    pub fn new(s: &Shot, c: &BallisticsConfig) -> Bullet {
        let mut direction = s.direction;
        normalize(&mut direction);
        let speed = max_f32(s.speed, 1e-3);
        Bullet {
            shot: *s,
            config: *c,
            start_position: s.origin,
            start_velocity: [
                direction[0] * speed,
                direction[1] * speed,
                direction[2] * speed,
            ],
            position: s.origin,
            direction,
            speed,
            max_speed: speed,
            power: s.power,
            impulse: s.impulse,
            armor_piercing: s.armor_piercing,
            // A single-player game flies every bullet with [bullet_manager]'s air
            // resistance (`CBulletManager::process_bullet`).
            air_resistance: c.air_resistance_k,
            time: 0.0,
            fly_distance: 0.0,
            done: false,
            ricochet_allowed: s.ricochet,
            ricochet_was: false,
            density_mode: false,
            density: 0.0,
            density_start: [0.0; 3],
        }
    }

    pub fn position(&self) -> [f32; 3] {
        self.position
    }

    pub fn direction(&self) -> [f32; 3] {
        self.direction
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn fly_distance(&self) -> f32 {
        self.fly_distance
    }

    pub fn done(&self) -> bool {
        self.done
    }

    pub fn shot(&self) -> &Shot {
        &self.shot
    }

    pub fn config(&self) -> &BallisticsConfig {
        &self.config
    }

    /// `trajectory_position`: a parabola slowed by the air until the air has taken
    /// the speed, then a fall.
    fn trajectory_position(&self, t: f32) -> [f32; 3] {
        let g = [0.0, -self.config.gravity, 0.0];
        let ar = self.air_resistance;
        let p0 = &self.start_position;
        let v0 = &self.start_velocity;
        let parabolic = |t: f32| {
            let h = t * t * 0.5;
            let mut o = [0.0f32; 3];
            for i in 0..3 {
                o[i] = p0[i] + v0[i] * t - v0[i] * ar * h + g[i] * h;
            }
            o
        };
        let parabolic_time = if ar > 0.0 {
            max_f32(0.0, 1.0 / ar - AIR_RESISTANCE_EPSILON)
        } else {
            1e9
        };
        let fall_time = t - parabolic_time;
        let mut out = [0.0f32; 3];
        if fall_time < 0.0 {
            if v0[0] * v0[0] + v0[2] * v0[2] > EPS {
                return parabolic(t);
            }
            for i in 0..3 {
                out[i] = p0[i] + v0[i] * t + g[i] * t * t * 0.5;
            }
            return out;
        }
        let pp = parabolic(parabolic_time);
        for i in 0..3 {
            let pv = v0[i] * max_f32(0.0, 1.0 - ar * parabolic_time) + g[i] * parabolic_time;
            out[i] = pp[i] + pv * fall_time + g[i] * fall_time * fall_time * 0.5;
        }
        out
    }

    /// Returns the next stretch of the flight (`dt` real seconds): whether there is
    /// one (false when the bullet's done), from, and to.
    pub fn advance(&mut self, dt: f32) -> (bool, [f32; 3], [f32; 3]) {
        let from = self.position;
        if self.done {
            return (false, from, from);
        }
        let t1 = self.time + dt * self.config.time_factor;
        let mut next = self.trajectory_position(t1);
        let mut step = distance(&self.position, &next);
        let max_dist = self.shot.max_distance;
        if self.fly_distance + step >= max_dist {
            // The rest of the range only (`try_update_bullet` stops at `max_dist`).
            let left = max_f32(0.0, max_dist - self.fly_distance);
            if step > EPS {
                for (n, &p) in next.iter_mut().zip(&self.position) {
                    *n = p + (*n - p) * (left / step);
                }
            }
            step = left;
            self.done = true;
        }
        // `trajectory_velocity` at the end of the stretch: the speed (and the power)
        // the air has left.
        let g = [0.0, -self.config.gravity, 0.0];
        let ar = self.air_resistance;
        let parabolic_time = if ar > 0.0 {
            max_f32(0.0, 2.0 / ar - AIR_RESISTANCE_EPSILON)
        } else {
            1e9
        };
        let mut vel = [0.0f32; 3];
        if t1 < parabolic_time {
            for i in 0..3 {
                vel[i] = self.start_velocity[i] * max_f32(0.0, 1.0 - ar * t1) + g[i] * t1;
            }
        } else {
            for i in 0..3 {
                vel[i] = self.start_velocity[i] * max_f32(0.0, 1.0 - ar * parabolic_time)
                    + g[i] * parabolic_time
                    + g[i] * (t1 - parabolic_time);
            }
        }
        self.speed = dot(&vel, &vel).sqrt();
        self.fly_distance += step;
        self.position = next;
        self.direction = vel;
        normalize(&mut self.direction);
        self.time = t1;
        if self.speed < max_f32(self.config.min_bullet_speed, 1.0) {
            self.done = true;
        }
        (step > 0.0 || !self.done, from, next)
    }

    fn restart(&mut self, from: &[f32; 3]) {
        self.start_position = *from;
        self.position = *from;
        self.start_velocity = self.direction.map(|d| d * self.speed);
        self.time = 0.0;
    }

    /// The bullet met a surface at `point` (the stretch's hit), with the surface's
    /// normal and its game material (`None` for an ordinary hard surface). The
    /// bullet carries on from there (ricochet or pierce) or stops, and the next
    /// `advance` continues the flight.
    pub fn hit_surface(
        &mut self,
        point: &[f32; 3],
        normal: &[f32; 3],
        material: Option<&GameMaterial>,
    ) -> Impact {
        let mut r = Impact::default();
        // The part of the stretch it didn't fly (the front end stopped it at the
        // point).
        let back = distance(&self.position, point);
        self.fly_distance = max_f32(0.0, self.fly_distance - back);
        self.position = *point;

        let mut n = *normal;
        normalize(&mut n);
        // Inside a material with density (Clear Sky on), the bullet is slowed by the
        // metres it went through.
        if self.density_mode {
            self.speed = max_f32(
                0.0,
                self.speed - distance(&self.density_start, point) * self.density,
            );
            self.density_mode = false;
        }
        if dot(&n, &self.direction) < 0.0
            && let Some(material) = material.filter(|m| m.density_factor > 0.0)
        {
            self.density_mode = true;
            self.density = material.density_factor;
            self.density_start = *point;
        }

        let old_speed = self.speed;
        let speed_factor = self.speed / self.max_speed;
        r.power = self.power * speed_factor;

        let mtl_ap = material.map_or(
            if self.config.shadow_of_chernobyl {
                0.0
            } else {
                1.0
            },
            |m| m.shoot_factor,
        );
        let mut shoot_factor = 0.0f32;
        if self.config.shadow_of_chernobyl {
            // How much gets through (the original game's firetrace).
            shoot_factor = mtl_ap * self.shot.pierce;
        } else if self.armor_piercing > EPS && self.armor_piercing >= mtl_ap {
            shoot_factor = (self.armor_piercing - mtl_ap) / self.armor_piercing;
        }

        if !self.config.shadow_of_chernobyl && mtl_ap.abs() < EPS {
            // Shot through freely (bushes).
            r.passed = true;
            self.restart(point);
            return r;
        }
        if self.shot.magnetic_beam && shoot_factor > EPS {
            self.armor_piercing -= mtl_ap * self.air_resistance;
            r.pierced = true;
            self.restart(point);
            return r;
        }

        // Ricochet: off at a shallow angle (a reflection with a little randomness).
        let d = dot(&self.direction, &n);
        let mut reflect = [0.0f32; 3];
        for i in 0..3 {
            reflect[i] = self.direction[i] - 2.0 * d * n[i];
        }
        let target = random_direction(&reflect, 10.0 * PI / 180.0);
        let ricochet_factor = dot(&self.direction, &target);
        let f = random_float(0.5, 0.8);
        let no_ricochet = material.is_some_and(|m| m.flags & GameMaterial::NO_RICOCHET != 0);
        let speed_scale;
        if f < ricochet_factor && !no_ricochet && self.ricochet_allowed {
            self.ricochet_allowed = false;
            speed_scale = clamp_f32(
                1.0 - dot(&self.direction, &n).abs() * self.config.collision_energy_min,
                0.0,
                self.config.collision_energy_max,
            );
            self.direction = target;
            self.ricochet_was = true;
            r.ricochet = true;
        } else if shoot_factor < EPS {
            speed_scale = 0.0; // stuck in it
            r.stopped = true;
        } else {
            // Through it, a little off course.
            speed_scale = shoot_factor;
            let off = random_direction(&self.direction, 2.0 * PI / 180.0);
            self.direction = off;
            for (p, d) in self.position.iter_mut().zip(&self.direction) {
                *p += d * 1e-3;
            }
            r.pierced = true;
        }
        self.speed *= speed_scale;
        let energy_lost = if old_speed > 0.0 {
            1.0 - self.speed / old_speed
        } else {
            1.0
        };
        r.impulse = self.impulse * speed_factor * energy_lost;
        if r.stopped || self.speed < max_f32(self.config.min_bullet_speed, 1.0) {
            self.done = true;
            r.stopped = true;
        } else {
            let position = self.position;
            self.restart(&position);
        }
        r
    }

    /// Returns the hit an impact makes on something alive (or breakable) at a bone.
    pub fn make_hit(&self, impact: &Impact, bone: &str) -> Hit {
        Hit {
            kind: self.shot.kind,
            power: impact.power,
            impulse: impact.impulse,
            armor_piercing: self.armor_piercing,
            bone: bone.to_string(),
            direction: self.direction,
            who: self.shot.who,
            weapon: self.shot.weapon,
            aim_bullet: self.shot.aim_bullet,
            ..Hit::default()
        }
    }

    /// Returns whether a bullet flying at the actor hits it (the hit probability
    /// test): the weapon's probability for the difficulty, counting fully from
    /// `hit_probability_max_dist`. The actor's own probability is not used, as in
    /// the C++.
    pub fn hits_actor(
        &self,
        _actor_hit_probability: f32,
        weapon_hit_probability: f32,
        shooter_factor: f32,
        distance_to_actor: f32,
    ) -> bool {
        // Level_bullet_manager_firetrace: the weapon's probability counts more the
        // farther the bullet flew.
        let flown = self.fly_distance + distance_to_actor;
        let dist_factor = min_f32(
            1.0,
            flown / max_f32(self.config.hit_probability_max_dist, 1e-3),
        );
        let ahp = dist_factor * weapon_hit_probability + (1.0 - dist_factor);
        random_float(0.0, 1.0) <= ahp * shooter_factor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::actor::Item;
    use crate::game::combat::seed_game_random;
    use crate::ini::NoFiles;

    const LTX: &str = concat!(
        "[bullet_manager]\ngravity_const = 9.81\nair_resistance_k = 1\nmin_bullet_speed = 3\ncollision_energy_min = 0.8\ncollision_energy_max = 0.6\nhit_probability_max_dist = 3\n",
        "[medkit]\nclass = S_FOOD\ninv_grid_x = 0\n",
        "[ammo_545]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\nk_dist = 1\nk_disp = 1\nk_hit = 1\nk_impulse = 1\nk_ap = 0.45\nimpair = 1\nbuck_shot = 1\ntracer = on\nwm_size = 0.05\nk_air_resistance = 1.6\n",
        "[ammo_buck]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 10\nk_ap = 0.0\nbuck_shot = 8\nk_disp = 2\n",
        "[wpn_ak]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = wpn_ak_hud\nhit_power = 0.31, 0.32, 0.33, 0.34\nhit_impulse = 100\nfire_distance = 200\n",
        "bullet_speed = 550\nrpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nfire_modes = 1, -1\nammo_class = ammo_545\nfire_dispersion_base = 0.33\n",
        "fire_dispersion_condition_factor = 15\nmisfire_start_condition = 0.6\nmisfire_end_condition = 0.1\nmisfire_start_prob = 0.003\nmisfire_end_prob = 0.043\n",
        "condition_shot_dec = 0.001\ncondition_queue_shot_dec = 0.0012\ncam_return = 0\ncam_relax_speed = 10\ncam_dispersion = 1.0\ncam_dispersion_inc = 0.5\n",
        "cam_dispersion_frac = 1.0\ncam_max_angle = 50\ncam_max_angle_horz = 5\ncam_step_angle_horz = 0.35\nzoom_cam_dispersion = 0.9\n",
        "PDM_disp_base = 0.5\nsnd_shoot = weapons\\ak74_shot\nsnd_empty = weapons\\gen_empty, 0.5\nzoom_enabled = true\n",
        "[wpn_knife]\nclass = WP_KNIFE\ninv_grid_x = 0\nslot = 0\nhit_power = 1.0\nhit_power_2 = 1.5\nhit_impulse = 10\nhit_impulse_2 = 50\nhit_type = wound\n",
        "hit_type_2 = wound\nfire_distance = 1.8\nbullet_speed = 1000\nrpm = 1000\nspash1_dist = 1.2\n",
    );

    #[test]
    fn the_hud_shows_the_addons_that_are_on() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[wpn_a]\nclass = WP_AK74\nrpm = 600\nhud = wpn_a_hud\nscope_status = 2\n",
                "silencer_status = 1\ngrenade_launcher_status = 2\n",
                "[wpn_a_hud]\nlauncher_bone = wpn_gl\n",
                "[wpn_b]\nclass = WP_PM\nrpm = 300\n",
            ),
            "",
            &NoFiles,
        ));
        let a = WeaponParams::get(&ini, "wpn_a").expect("a weapon");
        // Nothing attached: only its own silencer shows.
        assert_eq!(
            a.hud_addon_bones(&ini, 0),
            [
                ("wpn_scope".to_string(), false),
                ("wpn_silencer".to_string(), true),
                ("wpn_gl".to_string(), false),
                ("grenade".to_string(), false),
            ]
        );
        // The scope (1) and the grenade launcher (2) attached.
        let on = a.hud_addon_bones(&ini, 3);
        assert!(on[0].1 && on[1].1 && on[2].1);
        // A weapon that takes none shows none, whatever its flags say.
        let b = WeaponParams::get(&ini, "wpn_b").expect("a pistol");
        assert!(b.hud_addon_bones(&ini, 7).iter().all(|(_, shown)| !shown));
    }

    /// The weapons' part of the C++ tests' `TestCombat` that needs no actor (the
    /// rest is with the actor's).
    #[test]
    fn weapons_and_bullets() {
        let ini = Rc::new(Ini::parse(LTX, "", &NoFiles));
        let catalogue = Rc::new(ItemCatalogue::new(Some(ini.clone())));

        let ak = WeaponParams::get(&ini, "wpn_ak").expect("a weapon");
        assert!(
            (ak.one_shot_time - 0.1).abs() < 1e-5 && ak.fire_modes.len() == 2 && ak.mag_size == 30,
            "rpm, fire modes, magazine"
        );
        assert!(
            ak.hit_power[Difficulty::Master.index()] == 0.31
                && ak.hit_power[Difficulty::Novice.index()] == 0.34,
            "hit power by difficulty (master first)"
        );
        assert!(
            (ak.recoil.dispersion - std::f32::consts::PI / 180.0).abs() < 1e-5
                && !ak.recoil.return_mode
                && (ak.zoom_recoil.dispersion - 0.9 * std::f32::consts::PI / 180.0).abs() < 1e-5,
            "camera recoil and its zoom variant"
        );
        assert!(
            ak.sound("snd_empty").is_some_and(|s| s.volume == 0.5)
                && ak
                    .sound("snd_shoot")
                    .is_some_and(|s| s.file == "weapons\\ak74_shot"),
            "sounds with volumes"
        );
        assert!(
            (ak.misfire_probability(0.5) - (0.003 + 0.1 * 0.04 / 0.5)).abs() < 1e-5
                && ak.misfire_probability(0.9) == 0.0,
            "misfire probability by condition"
        );
        assert!(
            WeaponParams::get(&ini, "medkit").is_none()
                && WeaponParams::get(&ini, "ammo_545").is_none(),
            "not every section is a weapon"
        );
        assert!(
            Rc::ptr_eq(&ak, &WeaponParams::get(&ini, "wpn_ak").expect("a weapon")),
            "read once per config"
        );
        let again = Rc::new(Ini::parse(LTX, "", &NoFiles));
        assert!(
            !Rc::ptr_eq(&ak, &WeaponParams::get(&again, "wpn_ak").expect("a weapon")),
            "and once for another config"
        );

        // The knife: a swing, with the blow a moment later.
        let mut knife = Weapon::default();
        let knife_item = Rc::new(RefCell::new(Item {
            section: "wpn_knife".to_string(),
            ..Item::default()
        }));
        knife.bind(
            Some(knife_item),
            WeaponParams::get(&ini, "wpn_knife"),
            Some(catalogue.clone()),
        );
        knife.set_trigger2(true);
        let kc = FireContext::default();
        let k1 = knife.update(0.1, &kc);
        let k2 = knife.update(0.25, &kc);
        assert!(
            k1.shots.is_empty()
                && k1.swing
                && k1.swing_second
                && k2.shots.len() == 1
                && k2.shots[0].power == 1.5
                && k2.shots[0].max_distance == 1.8
                && k2.shots[0].kind == HitType::Wound,
            "the knife's second attack lands after the swing"
        );

        // A rifle in hand without an actor: ten shots a second, the magazine and the
        // wear.
        let mut rifle = Weapon::default();
        let rifle_item = Rc::new(RefCell::new(Item {
            section: "wpn_ak".to_string(),
            ammo: 30,
            ..Item::default()
        }));
        rifle.bind(Some(rifle_item.clone()), Some(ak.clone()), Some(catalogue));
        assert!(
            rifle.fire_mode() == -1 && rifle.params().is_some_and(|p| Rc::ptr_eq(p, &ak)),
            "automatic"
        );
        rifle.set_trigger(true);
        let mut shots = 0;
        for i in 0..60 {
            let ctx = FireContext {
                time: i as f32 / 60.0,
                ..FireContext::default()
            };
            shots += rifle.update(1.0 / 60.0, &ctx).shots.len() as i32;
        }
        rifle.set_trigger(false);
        rifle.update(
            0.2,
            &FireContext {
                time: 1.2,
                ..FireContext::default()
            },
        );
        assert!(
            (9..=11).contains(&shots) && rifle_item.borrow().ammo == 30 - shots,
            "600 rpm is ten a second"
        );
        assert!(
            rifle_item.borrow().condition < 1.0 && rifle_item.borrow().condition > 0.98,
            "shooting wears it"
        );
        assert!(rifle.recoil().pitch().abs() > 0.0, "the barrel climbs");
        rifle.prev_fire_mode();
        assert_eq!(rifle.fire_mode(), 1, "single shots");
        rifle.set_trigger(true);
        shots = 0;
        for i in 0..60 {
            let ctx = FireContext {
                time: 2.0 + i as f32 / 60.0,
                ..FireContext::default()
            };
            shots += rifle.update(1.0 / 60.0, &ctx).shots.len() as i32;
        }
        rifle.set_trigger(false);
        assert_eq!(shots, 1, "one press, one shot");
        rifle_item.borrow_mut().ammo = 0;
        rifle.set_trigger(true);
        let f = rifle.update(
            0.2,
            &FireContext {
                time: 3.0,
                ..FireContext::default()
            },
        );
        rifle.set_trigger(false);
        assert!(
            f.empty_click && f.want_reload && f.shots.is_empty(),
            "empty, it clicks"
        );

        // Bullets.
        let mut ballistics = BallisticsConfig::default();
        ballistics.load(&ini, "bullet_manager");
        let mut shot = Shot {
            speed: 550.0,
            power: 0.31,
            impulse: 100.0,
            max_distance: 200.0,
            armor_piercing: 0.45,
            ..Shot::default()
        };
        shot.origin[1] = 1.0;
        let mut b = Bullet::new(&shot, &ballistics);
        let (flying, _, to) = b.advance(0.1);
        assert!(
            flying && to[2] > 45.0 && to[2] < 55.0 && to[1] < 1.0,
            "slows in the air and drops"
        );
        let speed = b.speed();
        assert!(speed < 550.0 && speed > 400.0, "the air takes its speed");
        let wood = GameMaterial {
            shoot_factor: 0.1,
            ..GameMaterial::default()
        };
        let facing = [0.0f32, 0.0, -1.0];
        seed_game_random(7);
        let wooden = b.hit_surface(&to, &facing, Some(&wood));
        assert!(
            (wooden.pierced || wooden.ricochet)
                && !b.done()
                && wooden.power > 0.0
                && wooden.power < 0.31,
            "through thin wood, the power left by its speed"
        );
        let steel = GameMaterial {
            shoot_factor: 5.0,
            flags: GameMaterial::NO_RICOCHET,
            ..GameMaterial::default()
        };
        let mut b2 = Bullet::new(&shot, &ballistics);
        let (_, _, to2) = b2.advance(0.05);
        let stuck = b2.hit_surface(&to2, &facing, Some(&steel));
        assert!(
            stuck.stopped && b2.done() && stuck.impulse > 0.0,
            "stops in steel, pushing it"
        );
        let mut b3 = Bullet::new(&shot, &ballistics);
        let mut stretches = 0;
        while b3.advance(0.05).0 && stretches < 100 {
            stretches += 1;
        }
        assert!(
            b3.done() && (b3.fly_distance() - 200.0).abs() < 0.5,
            "done at its range"
        );
        let h = b.make_hit(&wooden, "bip01_spine");
        assert!(
            h.kind == HitType::FireWound && h.bone == "bip01_spine" && h.armor_piercing == 0.45,
            "the hit it makes"
        );
    }

    #[test]
    fn under_barrel_grenade_launcher_fires_vog25() {
        let ini = Rc::new(Ini::parse(
            concat!(
                "[ammo_545]\nbox_size = 30\nk_hit = 1\n",
                "[ammo_vog-25]\nbox_size = 1\nfake_grenade_name = wpn_fake_missile\n",
                "[wpn_addon_grenade_launcher]\ngrenade_vel = 32\n",
                "[wpn_ak74]\nclass = WP_AK74\nrpm = 600\nammo_mag_size = 30\nammo_class = ammo_545\n",
                "grenade_launcher_status = 2\ngrenade_launcher_name = wpn_addon_grenade_launcher\n",
                "grenade_class = ammo_vog-25\nhit_power = 0.5\n",
            ),
            "",
            &crate::ini::NoFiles,
        ));
        let cat = Rc::new(ItemCatalogue::new(Some(ini.clone())));
        let params = WeaponParams::get(&ini, "wpn_ak74").expect("ak74");
        assert_eq!(params.grenade_vel, 32.0);
        let item = Rc::new(RefCell::new(crate::game::actor::Item {
            id: 1,
            section: "wpn_ak74".to_string(),
            info: cat.get("wpn_ak74"),
            ammo: 30,
            addons: 2,
            grenade_ammo: 1,
            ..Default::default()
        }));
        let mut w = Weapon::default();
        w.bind(Some(item.clone()), Some(params), Some(cat));
        assert!(w.toggle_gl_mode() && w.gl_mode());
        w.set_trigger(true);
        let f = w.update(0.02, &FireContext::default());
        assert!(f.switched_gl && f.gl_shot_count == 1 && f.launched_grenades.len() == 1);
        assert_eq!(f.launched_grenades[0].missile_section, "wpn_fake_missile");
        assert_eq!(f.launched_grenades[0].velocity, [0.0, 0.0, 32.0]);
        assert_eq!(item.borrow().grenade_ammo, 0);
    }
}
