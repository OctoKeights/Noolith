//! Anomalies. The port of `Converter/NoolithData/src/Game/Anomaly.cpp`
//! (OpenXRay xrGame: `CCustomZone` and its kinds `CMosquitoBald`,
//! `CBaseGraviZone`/`CMincer`, `CRadioactiveZone`, `CVisualZone`/`CHairsZone`,
//! `CAmebaZone`, `CTorridZone`, `CNoGravityZone` and `CZoneCampfire`, and
//! `CZoneEffector`).
//!
//! It has a zone's settings from its section, its states (idle, awaking,
//! blowout, accumulate, disabled), the objects in it (entering, staying,
//! leaving) and what it does to them. The front end says what is near a zone
//! each frame, and shows or applies what comes out (hits, pulls, lifts,
//! particles, sounds, lights, artefacts thrown out). X-Ray space (metres, y up)
//! throughout.

use crate::cpp::{clamp_f32, f32_to_u32, max_f32, min_f32};
use crate::game::combat::{Hit, HitType, hit_type_from_name, random_float};
use crate::game::server_entities::{SpawnShape, SpawnShapeType, ZoneEntity, ZoneSpawnState};
use crate::ini::{Ini, get_item, item_count};
use crate::text::{atof, strtol, strtoul};

/// `SMALL_OBJECT_RADIUS`.
const SMALL_OBJECT_RADIUS: f32 = 0.6;
/// `EPS`.
const EPS: f32 = 0.00001;
/// `EPS_L`.
const EPS_L: f32 = 0.001;
/// `OVL_TIME`.
const CAMPFIRE_FADE: u32 = 3000;
/// What X-Ray does each frame (secondary hits, a mincer's hits and pulls, an
/// ameba's hits) is scaled to a frame of a 60 fps game here, so that it doesn't
/// hit harder at a higher frame rate.
const REFERENCE_FRAME_MS: f32 = 1000.0 / 60.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneKind {
    /// `CCustomZone`: states only.
    #[default]
    Custom,
    /// Electra, burner, acid mine, springboard, ...: hits at the blowout
    /// (`CMosquitoBald`).
    MosquitoBald,
    /// Gravitational mines: pull, lift and tear (`CMincer`).
    Mincer,
    /// Radiation and psy fields: a steady dose (`CRadioactiveZone`).
    Radioactive,
    /// Burning fuzz and rusty hair: a model that lashes out at movement
    /// (`CHairsZone`).
    Hairs,
    /// A model that slows and hits (`CAmebaZone`).
    Ameba,
    /// A fireball moving along a path (`CTorridZone`).
    Torrid,
    /// No gravity inside (`CNoGravityZone`).
    NoGravity,
    /// A campfire, turned on and off by scripts (`CZoneCampfire`).
    Campfire,
}

const CLASSES: [(&str, ZoneKind, ZoneEntity); 21] = [
    ("Z_ZONE", ZoneKind::Custom, ZoneEntity::Custom),
    ("Z_MBALD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous),
    ("Z_ACIDF", ZoneKind::MosquitoBald, ZoneEntity::Anomalous),
    ("Z_DEAD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous),
    ("ZS_MBALD", ZoneKind::MosquitoBald, ZoneEntity::Anomalous),
    ("Z_MINCER", ZoneKind::Mincer, ZoneEntity::Anomalous),
    ("Z_GALANT", ZoneKind::Mincer, ZoneEntity::Anomalous),
    ("ZS_GALAN", ZoneKind::Mincer, ZoneEntity::Anomalous),
    ("ZS_MINCE", ZoneKind::Mincer, ZoneEntity::Anomalous),
    ("Z_RADIO", ZoneKind::Radioactive, ZoneEntity::Anomalous),
    ("ZS_RADIO", ZoneKind::Radioactive, ZoneEntity::Anomalous),
    ("Z_BFUZZ", ZoneKind::Hairs, ZoneEntity::Visual),
    ("Z_RUSTYH", ZoneKind::Hairs, ZoneEntity::Visual),
    ("ZS_BFUZZ", ZoneKind::Hairs, ZoneEntity::Visual),
    ("Z_AMEBA", ZoneKind::Ameba, ZoneEntity::Visual),
    ("ZS_AMEBA", ZoneKind::Ameba, ZoneEntity::Visual),
    ("Z_TORRID", ZoneKind::Torrid, ZoneEntity::Torrid),
    ("ZS_TORRD", ZoneKind::Torrid, ZoneEntity::Torrid),
    ("Z_NOGRAV", ZoneKind::NoGravity, ZoneEntity::Anomalous),
    ("ZS_NGRAV", ZoneKind::NoGravity, ZoneEntity::Anomalous),
    ("Z_CFIRE", ZoneKind::Campfire, ZoneEntity::Anomalous),
];

/// Returns the text without the spaces, tabs and quotes round it.
fn trim(text: &str) -> &str {
    text.trim_matches(|c| c == ' ' || c == '\t' || c == '"')
}

/// A section's lines, read the way the zones read them.
struct Reader<'a> {
    ini: &'a Ini,
    section: &'a str,
}

impl Reader<'_> {
    fn has(&self, line: &str) -> bool {
        self.ini.line_exist(self.section, line)
    }

    fn str(&self, line: &str) -> String {
        self.ini
            .read_string(self.section, line)
            .map_or_else(String::new, |v| trim(v).to_string())
    }

    fn f(&self, line: &str, fallback: f32) -> f32 {
        self.ini
            .read_string(self.section, line)
            .map_or(fallback, |v| atof(v) as f32)
    }

    fn i(&self, line: &str, fallback: i32) -> i32 {
        self.ini
            .read_string(self.section, line)
            .map_or(fallback, |v| strtol(v).0)
    }

    fn u(&self, line: &str, fallback: u32) -> u32 {
        self.ini
            .read_string(self.section, line)
            .map_or(fallback, strtoul)
    }

    fn b(&self, line: &str, fallback: bool) -> bool {
        self.ini
            .read_string(self.section, line)
            .map_or(fallback, |v| Ini::is_bool(trim(v)))
    }
}

fn length(v: &[f32]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn distance(a: &[f32], b: &[f32]) -> f32 {
    length(&[a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}

fn random_hit_direction() -> [f32; 3] {
    let x = random_float(-0.5, 0.5);
    let y = random_float(0.0, 1.0);
    let z = random_float(-0.5, 0.5);
    let mut out = [x, y, z];
    let l = length(&out);
    if l > 0.0 {
        for v in &mut out {
            *v /= l;
        }
    } else {
        out[1] = 1.0;
    }
    out
}

/// `Fvector::random_dir`.
fn random_direction() -> [f32; 3] {
    let z = random_float(-1.0, 1.0);
    // The C++ writes 6.2831853f, which is the same float.
    let a = random_float(0.0, std::f32::consts::TAU);
    let r = max_f32(0.0, 1.0 - z * z).sqrt();
    [r * a.cos(), r * a.sin(), z]
}

fn by_size<'a>(small: &'a str, big: &'a str, radius: f32) -> &'a str {
    if radius < SMALL_OBJECT_RADIUS {
        small
    } else {
        big
    }
}

/// Returns a section's class ("ZS_MBALD", "Z_MINCER", ...) as the zone kind and
/// its server class, or `None` if it's not an anomaly.
pub fn zone_kind_of(clsid: &str) -> Option<(ZoneKind, ZoneEntity)> {
    let c = trim(clsid).to_ascii_uppercase();
    CLASSES
        .iter()
        .find(|known| known.0 == c)
        .map(|known| (known.1, known.2))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneState {
    #[default]
    Idle,
    Awaking,
    Blowout,
    Accumulate,
    Disabled,
}

/// What a zone's section says (`CCustomZone::Load`, `net_Spawn`, and the kinds'
/// `Load`). Times are in ms.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneSettings {
    pub kind: ZoneKind,
    pub section: String,

    /// An object that's not alive is left alone after this long in the zone.
    pub disable_hit_time: i32,
    /// The same, for small ones.
    pub disable_hit_time_small: i32,
    /// Its idle particles stop after this long.
    pub disable_idle_time: i32,
    pub hit_impulse_scale: f32,
    pub effective_radius: f32,
    pub hit_type: HitType,
    pub ignore_non_alive: bool,
    pub ignore_small: bool,
    pub ignore_artefacts: bool,
    /// Idle (none), awaking, blowout and accumulate.
    pub state_time: [i32; 4],
    pub blowout_once: bool,

    pub idle_sound: String,
    pub accum_sound: String,
    pub awake_sound: String,
    pub blowout_sound: String,
    pub hit_sound: String,
    pub entrance_sound: String,
    pub idle_particles: String,
    pub blowout_particles: String,
    pub accum_particles: String,
    pub awake_particles: String,
    pub entrance_particles_small: String,
    pub entrance_particles_big: String,
    pub hit_particles_small: String,
    pub hit_particles_big: String,
    /// On the objects inside.
    pub idle_object_particles_small: String,
    pub idle_object_particles_big: String,
    pub idle_object_particles_dont_stop: bool,
    pub bolt_entrance_particles: String,

    /// The effector's section.
    pub postprocess: String,
    /// Its .ppe.
    pub postprocess_file: String,
    /// In parts of the zone's radius.
    pub postprocess_radius_min: f32,
    pub postprocess_radius_max: f32,

    pub blowout_particles_time: u32,
    pub blowout_light_time: u32,
    pub blowout_sound_time: u32,
    pub blowout_explosion_time: u32,
    pub blowout_wind: bool,
    pub wind_time_start: u32,
    pub wind_time_peak: u32,
    pub wind_time_end: u32,
    pub wind_power: f32,

    pub blowout_light: bool,
    pub light_color: [f32; 3],
    pub light_range: f32,
    /// In seconds.
    pub light_time: f32,
    pub light_height: f32,

    pub idle_light: bool,
    pub idle_light_range: f32,
    pub idle_light_range_delta: f32,
    pub idle_light_height: f32,
    /// lanims.xr.
    pub idle_light_animation: String,
    pub idle_light_shadow: bool,
    pub idle_light_volumetric: bool,

    pub spawn_artefacts: bool,
    pub artefact_spawn_probability: f32,
    pub artefact_spawn_particles: String,
    pub artefact_born_sound: String,
    pub throw_out_power: f32,
    pub artefact_spawn_height: f32,
    /// Section and probability (normalised).
    pub artefacts: Vec<(String, f32)>,

    pub secondary_hit: bool,
    pub secondary_hit_power: f32,
    /// -1 for the spawn's power.
    pub max_start_power: f32,
    pub attenuation: f32,

    // `CBaseGraviZone`.
    pub throw_in_impulse: f32,
    pub throw_in_impulse_alive: f32,
    pub throw_in_atten: f32,
    pub blowout_radius_percent: f32,
    pub tele_height: f32,
    pub time_to_tele: u32,
    pub tele_pause: u32,
    pub tele_particles_small: String,
    pub tele_particles_big: String,
    // `CMincer`.
    pub tearing_particles: String,
    pub torn_particles: String,
    pub tearing_sound: String,
    pub throw_out_impulse: f32,
    pub actor_blowout_radius_percent: f32,
    // `CHairsZone`.
    pub min_speed_to_react: f32,
    // `CVisualZone`.
    pub attack_animation_start: u32,
    pub attack_animation_end: u32,
    // `CAmebaZone`.
    pub max_velocity_in_zone: f32,
    // `CZoneCampfire`.
    pub disabled_particles: String,
    pub enabling_particles: String,
    pub disabled_sound: String,
}

impl Default for ZoneSettings {
    fn default() -> Self {
        ZoneSettings {
            kind: ZoneKind::Custom,
            section: String::new(),
            disable_hit_time: -1,
            disable_hit_time_small: -1,
            disable_idle_time: -1,
            hit_impulse_scale: 1.0,
            effective_radius: 1.0,
            hit_type: HitType::Wound,
            ignore_non_alive: false,
            ignore_small: false,
            ignore_artefacts: false,
            state_time: [-1, 0, 0, 0],
            blowout_once: false,
            idle_sound: String::new(),
            accum_sound: String::new(),
            awake_sound: String::new(),
            blowout_sound: String::new(),
            hit_sound: String::new(),
            entrance_sound: String::new(),
            idle_particles: String::new(),
            blowout_particles: String::new(),
            accum_particles: String::new(),
            awake_particles: String::new(),
            entrance_particles_small: String::new(),
            entrance_particles_big: String::new(),
            hit_particles_small: String::new(),
            hit_particles_big: String::new(),
            idle_object_particles_small: String::new(),
            idle_object_particles_big: String::new(),
            idle_object_particles_dont_stop: false,
            bolt_entrance_particles: String::new(),
            postprocess: String::new(),
            postprocess_file: String::new(),
            postprocess_radius_min: 0.0,
            postprocess_radius_max: 0.0,
            blowout_particles_time: 0,
            blowout_light_time: 0,
            blowout_sound_time: 0,
            blowout_explosion_time: 0,
            blowout_wind: false,
            wind_time_start: 0,
            wind_time_peak: 0,
            wind_time_end: 0,
            wind_power: 0.0,
            blowout_light: false,
            light_color: [1.0, 1.0, 1.0],
            light_range: 0.0,
            light_time: 0.0,
            light_height: 0.0,
            idle_light: false,
            idle_light_range: 0.0,
            idle_light_range_delta: 0.25,
            idle_light_height: 0.0,
            idle_light_animation: String::new(),
            idle_light_shadow: true,
            idle_light_volumetric: false,
            spawn_artefacts: false,
            artefact_spawn_probability: 0.0,
            artefact_spawn_particles: String::new(),
            artefact_born_sound: String::new(),
            throw_out_power: 0.0,
            artefact_spawn_height: 0.0,
            artefacts: Vec::new(),
            secondary_hit: false,
            secondary_hit_power: 0.0,
            max_start_power: -1.0,
            attenuation: 1.0,
            throw_in_impulse: 0.0,
            throw_in_impulse_alive: 0.0,
            throw_in_atten: 0.0,
            blowout_radius_percent: 0.0,
            tele_height: 0.0,
            time_to_tele: 0,
            tele_pause: 0,
            tele_particles_small: String::new(),
            tele_particles_big: String::new(),
            tearing_particles: String::new(),
            torn_particles: String::new(),
            tearing_sound: String::new(),
            throw_out_impulse: 0.0,
            actor_blowout_radius_percent: 0.5,
            min_speed_to_react: 0.0,
            attack_animation_start: 0,
            attack_animation_end: 0,
            max_velocity_in_zone: 1.0,
            disabled_particles: String::new(),
            enabling_particles: String::new(),
            disabled_sound: String::new(),
        }
    }
}

impl ZoneSettings {
    /// Reads a zone's section. Returns false if there is no such section. What the
    /// section leaves out keeps the value it had.
    pub fn load(&mut self, ini: &Ini, section: &str, kind: ZoneKind) -> bool {
        if !ini.section_exist(section) {
            return false;
        }
        self.kind = kind;
        self.section = section.to_string();
        let r = Reader { ini, section };

        self.load_hit(&r);
        self.load_effects(&r);
        self.load_postprocess(&r);
        self.load_blowout(&r);
        self.load_lights(&r);
        self.load_artefacts(&r);
        self.load_hit_power(&r);
        self.load_kind_lines(&r);
        true
    }

    /// The hit, what the zone ignores and how long each state lasts.
    fn load_hit(&mut self, r: &Reader) {
        self.disable_hit_time = r.i("disable_time", -1);
        self.disable_hit_time_small = r.i("disable_time_small", -1);
        self.disable_idle_time = r.i("disable_idle_time", -1);
        self.hit_impulse_scale = r.f("hit_impulse_scale", 1.0);
        self.effective_radius = r.f("effective_radius", 1.0);
        self.hit_type = hit_type_from_name(&r.str("hit_type"));
        self.ignore_non_alive = r.b("ignore_nonalive", false);
        self.ignore_small = r.b("ignore_small", false);
        self.ignore_artefacts = r.b("ignore_artefacts", false);

        self.state_time[0] = -1;
        self.state_time[1] = r.i("awaking_time", 0);
        self.state_time[2] = r.i("blowout_time", 0);
        self.state_time[3] = r.i("accamulate_time", 0);
    }

    /// The sounds and particles of each state, and of what enters the zone.
    fn load_effects(&mut self, r: &Reader) {
        self.idle_sound = r.str("idle_sound");
        self.accum_sound = r.str("accum_sound");
        self.awake_sound = r.str("awake_sound");
        self.blowout_sound = r.str("blowout_sound");
        self.hit_sound = r.str("hit_sound");
        self.entrance_sound = r.str("entrance_sound");
        self.idle_particles = r.str("idle_particles");
        self.blowout_particles = r.str("blowout_particles");
        self.blowout_once = r.b("blowout_once", false);
        self.accum_particles = r.str("accum_particles");
        self.awake_particles = r.str("awake_particles");
        self.entrance_particles_small = r.str("entrance_small_particles");
        self.entrance_particles_big = r.str("entrance_big_particles");
        self.hit_particles_small = r.str("hit_small_particles");
        self.hit_particles_big = r.str("hit_big_particles");
        self.idle_object_particles_small = r.str("idle_small_particles");
        self.idle_object_particles_big = r.str("idle_big_particles");
        self.idle_object_particles_dont_stop = r.b("idle_particles_dont_stop", false);
        self.bolt_entrance_particles = r.str("bolt_entrance_particles");
    }

    /// The postprocess near the zone, from its own section.
    fn load_postprocess(&mut self, r: &Reader) {
        self.postprocess = r.str("postprocess");
        if !self.postprocess.is_empty() && r.ini.section_exist(&self.postprocess) {
            let p = Reader {
                ini: r.ini,
                section: &self.postprocess,
            };
            self.postprocess_file = if p.has("pp_eff_name") {
                p.str("pp_eff_name")
            } else {
                p.str("ppe_file")
            };
            self.postprocess_radius_min = p.f("radius_min", 0.0);
            self.postprocess_radius_max = p.f("radius_max", 0.0);
        }
    }

    /// The blowout's moments, no later than its end, and its wind.
    fn load_blowout(&mut self, r: &Reader) {
        let blowout_time = self.state_time[2];
        let moment = |line: &str| {
            let t = r.u(line, 0);
            if t as i32 > blowout_time {
                blowout_time.max(0) as u32
            } else {
                t
            }
        };
        self.blowout_particles_time = moment("blowout_particles_time");
        self.blowout_light_time = moment("blowout_light_time");
        self.blowout_sound_time = moment("blowout_sound_time");
        self.blowout_explosion_time = moment("blowout_explosion_time");

        self.blowout_wind = r.b("blowout_wind", false);
        if self.blowout_wind {
            self.wind_time_start = r.u("blowout_wind_time_start", 0);
            self.wind_time_peak = r.u(
                "blowout_wind_time_peak",
                self.wind_time_start.wrapping_add(1),
            );
            self.wind_time_end = r.u("blowout_wind_time_end", self.wind_time_peak.wrapping_add(1));
            if (self.wind_time_end as i32) < self.state_time[2] {
                self.wind_time_end = self.state_time[2].saturating_sub(1).max(0) as u32;
            }
            self.wind_power = r.f("blowout_wind_power", 0.0);
            if !(self.wind_time_start < self.wind_time_peak
                && self.wind_time_peak < self.wind_time_end)
            {
                self.blowout_wind = false;
            }
        }
    }

    /// The blowout's light and the idle light.
    fn load_lights(&mut self, r: &Reader) {
        self.blowout_light = r.b("blowout_light", false);
        if self.blowout_light {
            let c = r.str("light_color");
            for (i, colour) in self.light_color.iter_mut().enumerate() {
                *colour = atof(&get_item(&c, i as u32, ',')) as f32;
            }
            self.light_range = r.f("light_range", 0.0);
            self.light_time = r.f("light_time", 0.0);
            self.light_height = r.f("light_height", 0.0);
        }

        self.idle_light = r.b("idle_light", false);
        if self.idle_light {
            self.idle_light_range = r.f("idle_light_range", 0.0);
            self.idle_light_range_delta = r.f("idle_light_range_delta", 0.25);
            self.idle_light_animation = r.str("idle_light_anim");
            self.idle_light_height = r.f("idle_light_height", 0.0);
            self.idle_light_volumetric = r.b("idle_light_volumetric", false);
            self.idle_light_shadow = r.b("idle_light_shadow", true);
        }
    }

    /// The artefacts a blowout spawns, with their probabilities scaled to add up
    /// to 1.
    fn load_artefacts(&mut self, r: &Reader) {
        self.spawn_artefacts = r.b("spawn_blowout_artefacts", false);
        if self.spawn_artefacts {
            self.artefact_spawn_probability = r.f("artefact_spawn_probability", 0.0);
            self.artefact_spawn_particles = r.str("artefact_spawn_particles");
            self.artefact_born_sound = r.str("artefact_born_sound");
            self.throw_out_power = r.f("throw_out_power", 0.0);
            self.artefact_spawn_height = r.f("artefact_spawn_height", 0.0);
            let list = r.str("artefacts");
            let n = item_count(&list, ',') / 2;
            let mut total = 0.0f32;
            self.artefacts.clear();
            for i in 0..n {
                let item = get_item(&list, i * 2, ',');
                let name = trim(&item);
                let p = atof(&get_item(&list, i * 2 + 1, ',')) as f32;
                if !name.is_empty() {
                    self.artefacts.push((name.to_string(), p));
                    total += p;
                }
            }
            if total > 0.0 {
                for a in &mut self.artefacts {
                    a.1 /= total;
                }
            } else {
                self.spawn_artefacts = false;
            }
        }
    }

    /// The secondary hit, the starting power and its attenuation.
    fn load_hit_power(&mut self, r: &Reader) {
        self.secondary_hit = r.b("use_secondary_hit", false);
        self.secondary_hit_power = if self.secondary_hit {
            r.f("secondary_hit_power", 0.0)
        } else {
            0.0
        };
        self.max_start_power = if r.has("max_start_power") {
            r.f("max_start_power", 0.0)
        } else {
            -1.0
        };
        self.attenuation = r.f("attenuation", 1.0);
    }

    /// The lines only some kinds of zone have (`CMincer::Load`, `CHairsZone::Load`,
    /// `CAmebaZone::Load` and `CCampfire`).
    fn load_kind_lines(&mut self, r: &Reader) {
        if self.kind == ZoneKind::Mincer {
            self.throw_in_impulse = r.f("throw_in_impulse", 0.0);
            self.throw_in_impulse_alive = r.f("throw_in_impulse_alive", 0.0);
            self.throw_in_atten = r.f("throw_in_atten", 0.0);
            self.blowout_radius_percent = r.f("blowout_radius_percent", 0.0);
            self.tele_height = r.f("tele_height", 0.0);
            self.time_to_tele = r.u("time_to_tele", 0);
            self.tele_pause = r.u("tele_pause", 0);
            self.tele_particles_small = r.str("tele_particles_small");
            self.tele_particles_big = r.str("tele_particles_big");
            self.tearing_particles = r.str("tearing_particles");
            self.torn_particles = r.str("torn_particles");
            self.tearing_sound = r.str("body_tearing_sound");
            self.throw_out_impulse = r.f("throw_out_impulse", 0.0);
            self.actor_blowout_radius_percent = r.f("actor_blowout_radius_percent", 0.5);
        }
        if self.kind == ZoneKind::Hairs {
            self.min_speed_to_react = r.f("min_speed_to_react", 0.0);
        }
        if self.kind == ZoneKind::Hairs || self.kind == ZoneKind::Ameba {
            self.attack_animation_start = r.u("attack_animation_start", 0);
            self.attack_animation_end = r.u("attack_animation_end", 0);
        }
        if self.kind == ZoneKind::Ameba {
            self.max_velocity_in_zone = r.f("max_velocity_in_zone", 1.0);
        }
        if self.kind == ZoneKind::Campfire {
            self.disabled_particles = r.str("disabled_particles");
            self.enabling_particles = r.str("enabling_particles");
            self.disabled_sound = r.str("disabled_sound");
        }
    }
}

/// Something near a zone, as the front end sees it this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneObject {
    /// The front end's own id for it.
    pub id: u32,
    /// `Position()`: a character's feet.
    pub position: [f32; 3],
    /// `Center()`: the middle of its model.
    pub centre: [f32; 3],
    /// `Radius()`.
    pub radius: f32,
    /// In kg.
    pub mass: f32,
    /// In m/s.
    pub speed: f32,
    /// True for a person or a monster (`CEntityAlive`), alive or dead.
    pub creature: bool,
    pub alive: bool,
    /// True for the player.
    pub actor: bool,
    pub artefact: bool,
    pub bolt: bool,
    /// True if it has a physics body to push (a skeleton's bodies, an item's).
    pub physics: bool,
}

impl Default for ZoneObject {
    fn default() -> Self {
        ZoneObject {
            id: 0,
            position: [0.0; 3],
            centre: [0.0; 3],
            radius: 0.5,
            mass: 1.0,
            speed: 0.0,
            creature: false,
            alive: false,
            actor: false,
            artefact: false,
            bolt: false,
            physics: true,
        }
    }
}

/// A hit for an object in the zone: power, type, direction and impulse (for the
/// body).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneHit {
    pub id: u32,
    pub hit: Hit,
}

/// Pulled toward the zone: a living creature moves (a velocity in m/s, added to
/// its own this frame), and a body is pushed (an impulse).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ZonePull {
    pub id: u32,
    pub direction: [f32; 3],
    pub velocity: f32,
    pub impulse: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ZoneLiftKind {
    #[default]
    Raise,
    Release,
    Throw,
}

/// Telekinesis: a body lifted toward a point (`time`: for how long, in ms),
/// released, or thrown out (an impulse along `direction`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ZoneLift {
    pub kind: ZoneLiftKind,
    pub id: u32,
    pub target: [f32; 3],
    pub strength: f32,
    pub time: u32,
    pub direction: [f32; 3],
    pub impulse: f32,
}

/// Particles and a sound, once: at a place, or on an object (`object` != 0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneEffect {
    pub particles: String,
    pub sound: String,
    pub position: [f32; 3],
    pub object: u32,
}

/// Particles kept on an object while it's in the zone (start or stop).
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneObjectParticles {
    pub id: u32,
    pub particles: String,
    pub start: bool,
}

/// An artefact thrown out at the blowout (`CCustomZone::BornArtefact`,
/// `ThrowOutArtefact`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZoneArtefact {
    pub section: String,
    pub position: [f32; 3],
    pub direction: [f32; 3],
    pub impulse: f32,
    pub particles: String,
    pub sound: String,
}

/// A no-gravity zone: gravity off for an object inside, and on again once it's
/// out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoneGravity {
    pub id: u32,
    pub on: bool,
}

/// An ameba zone: the most a creature inside may move (m/s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoneSpeedLimit {
    pub id: u32,
    pub speed: f32,
}

/// What a zone did this frame, for the front end to apply and show.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneFrame {
    pub hits: Vec<ZoneHit>,
    pub pulls: Vec<ZonePull>,
    pub lifts: Vec<ZoneLift>,
    pub effects: Vec<ZoneEffect>,
    pub object_particles: Vec<ZoneObjectParticles>,
    pub artefacts: Vec<ZoneArtefact>,
    pub gravity: Vec<ZoneGravity>,
    pub speed_limits: Vec<ZoneSpeedLimit>,
    pub entered: Vec<u32>,
    pub left: Vec<u32>,
    /// A visual zone's model: the cycle to play now ("" to leave it as it is).
    pub animation: String,
    /// True when it was switched on or off. Its idle particles, sound and light
    /// follow `enabled()`.
    pub idle_changed: bool,
    /// The weather's wind strength while its blowout wind blows (-1 for no change).
    pub wind: f32,
    /// True when the wind goes back to what it was.
    pub wind_stopped: bool,
    pub blowout_light_started: bool,
    pub state_changed: bool,
}

impl Default for ZoneFrame {
    fn default() -> Self {
        ZoneFrame {
            hits: Vec::new(),
            pulls: Vec::new(),
            lifts: Vec::new(),
            effects: Vec::new(),
            object_particles: Vec::new(),
            artefacts: Vec::new(),
            gravity: Vec::new(),
            speed_limits: Vec::new(),
            entered: Vec::new(),
            left: Vec::new(),
            animation: String::new(),
            idle_changed: false,
            wind: -1.0,
            wind_stopped: false,
            blowout_light_started: false,
            state_changed: false,
        }
    }
}

impl ZoneFrame {
    pub fn clear(&mut self) {
        self.hits.clear();
        self.pulls.clear();
        self.lifts.clear();
        self.effects.clear();
        self.object_particles.clear();
        self.artefacts.clear();
        self.gravity.clear();
        self.speed_limits.clear();
        self.entered.clear();
        self.left.clear();
        self.animation.clear();
        self.idle_changed = false;
        self.wind = -1.0;
        self.wind_stopped = false;
        self.blowout_light_started = false;
        self.state_changed = false;
    }
}

/// An object in the zone.
#[derive(Clone, Debug)]
struct Info {
    id: u32,
    object: ZoneObject,
    /// In ms.
    time_in_zone: u32,
    small: bool,
    non_alive: bool,
    ignore: bool,
    /// In seconds (radioactive zones).
    time_affected: f32,
    tele: bool,
    torn: bool,
}

fn add_hit(
    info: &Info,
    direction: &[f32; 3],
    power: f32,
    impulse: f32,
    kind: HitType,
    out: &mut ZoneFrame,
) {
    let mut hit = Hit {
        kind,
        power,
        impulse,
        direction: *direction,
        ..Hit::default()
    };
    hit.bone.clear();
    out.hits.push(ZoneHit { id: info.id, hit });
}

#[derive(Clone, Debug)]
pub struct Zone {
    settings: ZoneSettings,
    shapes: Vec<SpawnShape>,
    startup_animation: String,
    attack_animation: String,
    /// This frame against a 60 fps one (what X-Ray does each frame).
    frame_scale: f32,
    frame_number: u32,
    /// `AffectObjects` once a frame.
    affect_frame: u32,
    /// Rows i, j, k and c.
    xform: [f32; 12],
    /// Local.
    sphere_centre: [f32; 3],
    sphere_radius: f32,
    max_power: f32,
    state: ZoneState,
    state_time: i32,
    previous_state_time: i32,
    /// The ms since setup.
    time_global: u64,
    ms_remainder: f32,
    /// True if something not ignored is inside.
    active: bool,
    inside: Vec<Info>,
    use_on_off: bool,
    time_to_enable: u32,
    time_to_disable: u32,
    time_shift: u32,
    last_blowout_update: bool,
    /// The ms of `time_global` when the blowout light is out.
    light_time_left: f32,
    wind_active: bool,
    distance_to_camera: f32,
    tele_time: u32,
    /// Artefacts waiting in the zone.
    prefetched: Vec<String>,
    turned_on: bool,
    /// For a campfire, when its fade ends (ms of `time_global`), or 0 for not
    /// fading.
    turn_time: u64,
}

impl Default for Zone {
    fn default() -> Self {
        Zone {
            settings: ZoneSettings::default(),
            shapes: Vec::new(),
            startup_animation: String::new(),
            attack_animation: String::new(),
            frame_scale: 1.0,
            frame_number: 0,
            affect_frame: 0xFFFF_FFFF,
            xform: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
            sphere_centre: [0.0; 3],
            sphere_radius: 1.0,
            max_power: 0.0,
            state: ZoneState::Idle,
            state_time: 0,
            previous_state_time: 0,
            time_global: 0,
            ms_remainder: 0.0,
            active: false,
            inside: Vec::new(),
            use_on_off: false,
            time_to_enable: 0,
            time_to_disable: 0,
            time_shift: 0,
            last_blowout_update: false,
            light_time_left: 0.0,
            wind_active: false,
            distance_to_camera: 1e30,
            tele_time: 0,
            prefetched: Vec::new(),
            turned_on: true,
            turn_time: 0,
        }
    }
}

/// `XFORM`: `Fmatrix::setXYZ(angles)` = `setHPB(y, x, z)`, then the position.
fn zone_xform(position: &[f32; 3], angles: &[f32; 3]) -> [f32; 12] {
    let (h, p, b) = (angles[1], angles[0], angles[2]);
    let (sh, ch, sp, cp, sb, cb) = (h.sin(), h.cos(), p.sin(), p.cos(), b.sin(), b.cos());
    let (cc, cs, sc, ss) = (ch * cb, ch * sb, sh * cb, sh * sb);
    [
        cc - sp * ss,
        -cp * sb,
        sp * cs + sc,
        sp * sc + cs,
        cp * cb,
        ss - sp * cc,
        -cp * sh,
        sp,
        cp * ch,
        position[0],
        position[1],
        position[2],
    ]
}

impl Zone {
    // ---- Setup and geometry ----

    /// Sets up the zone of a spawn: its section's settings, and the spawn's shapes
    /// and power, placed at `position` with `angles` (X-Ray's `o_Angle`, radians).
    /// Returns false if the section isn't a zone the game can use.
    pub fn setup(
        &mut self,
        ini: &Ini,
        section: &str,
        kind: ZoneKind,
        spawn: &ZoneSpawnState,
        position: &[f32; 3],
        angles: &[f32; 3],
    ) -> bool {
        if !self.settings.load(ini, section, kind) || spawn.shapes.is_empty() {
            return false;
        }
        self.shapes = spawn.shapes.clone();
        self.startup_animation = spawn.startup_animation.clone();
        self.attack_animation = spawn.attack_animation.clone();

        self.xform = zone_xform(position, angles);
        self.compute_bounds();

        self.max_power = if self.settings.max_start_power >= 0.0 {
            self.settings.max_start_power
        } else {
            spawn.max_power
        };
        self.time_to_disable = spawn.disabled_time.wrapping_mul(1000);
        self.time_to_enable = spawn.enabled_time.wrapping_mul(1000);
        self.time_shift = spawn.start_time_shift.wrapping_mul(1000);
        self.use_on_off = self.time_to_disable != 0 && self.time_to_enable != 0;

        self.state = ZoneState::Idle;
        self.state_time = 0;
        self.previous_state_time = 0;
        self.time_global = 0;
        self.ms_remainder = 0.0;
        self.inside.clear();
        self.prefetched.clear();
        self.turned_on = true;
        self.turn_time = 0;
        // An artefact waits in the zone for its blowout (`PrefetchArtefacts`).
        if self.settings.spawn_artefacts && !self.settings.artefacts.is_empty() {
            let pick = random_float(0.0, 1.0 - EPS_L);
            let mut threshold = 0.0f32;
            for a in &self.settings.artefacts {
                threshold += a.1;
                if pick < threshold {
                    self.prefetched.push(a.0.clone());
                    break;
                }
            }
            if self.prefetched.is_empty() {
                self.prefetched.push(
                    self.settings.artefacts[self.settings.artefacts.len() - 1]
                        .0
                        .clone(),
                );
            }
        }
        true
    }

    /// `CCF_Shape::ComputeBounds`: one sphere is its own bounds, and anything else
    /// the sphere around their box.
    fn compute_bounds(&mut self) {
        if self.shapes.len() == 1 && self.shapes[0].kind == SpawnShapeType::Sphere {
            self.sphere_centre
                .copy_from_slice(&self.shapes[0].sphere[..3]);
            self.sphere_radius = self.shapes[0].sphere[3];
        } else {
            let mut lo = [1e30f32; 3];
            let mut hi = [-1e30f32; 3];
            let mut add = |v: &[f32; 3]| {
                for i in 0..3 {
                    lo[i] = min_f32(lo[i], v[i]);
                    hi[i] = max_f32(hi[i], v[i]);
                }
            };
            for s in &self.shapes {
                if s.kind == SpawnShapeType::Sphere {
                    add(&[
                        s.sphere[0] - s.sphere[3],
                        s.sphere[1] - s.sphere[3],
                        s.sphere[2] - s.sphere[3],
                    ]);
                    add(&[
                        s.sphere[0] + s.sphere[3],
                        s.sphere[1] + s.sphere[3],
                        s.sphere[2] + s.sphere[3],
                    ]);
                    continue;
                }
                let m = &s.box_matrix;
                for corner in 0..8 {
                    let u = if corner & 1 != 0 { 0.5f32 } else { -0.5 };
                    let v = if corner & 2 != 0 { 0.5f32 } else { -0.5 };
                    let w = if corner & 4 != 0 { 0.5f32 } else { -0.5 };
                    let mut q = [0.0f32; 3];
                    for i in 0..3 {
                        q[i] = m[i] * u + m[3 + i] * v + m[6 + i] * w + m[9 + i];
                    }
                    add(&q);
                }
            }
            let mut d = [0.0f32; 3];
            for i in 0..3 {
                self.sphere_centre[i] = (lo[i] + hi[i]) * 0.5;
                d[i] = hi[i] - self.sphere_centre[i];
            }
            self.sphere_radius = length(&d);
        }
    }

    pub fn settings(&self) -> &ZoneSettings {
        &self.settings
    }

    pub fn state(&self) -> ZoneState {
        self.state
    }

    pub fn enabled(&self) -> bool {
        self.state != ZoneState::Disabled
    }

    pub fn position(&self) -> [f32; 3] {
        [self.xform[9], self.xform[10], self.xform[11]]
    }

    /// Returns the radius of the sphere around its collision form (`Radius()`).
    pub fn radius(&self) -> f32 {
        self.sphere_radius
    }

    pub fn max_power(&self) -> f32 {
        self.max_power
    }

    /// Returns a visual zone's model cycle (from its spawn) that it idles in.
    pub fn startup_animation(&self) -> &str {
        &self.startup_animation
    }

    /// Returns the one it lashes out with.
    pub fn attack_animation(&self) -> &str {
        &self.attack_animation
    }

    pub fn shapes(&self) -> &[SpawnShape] {
        &self.shapes
    }

    pub fn is_on(&self) -> bool {
        self.turned_on
    }

    /// Returns the time since it was set up, in seconds.
    pub fn time(&self) -> f32 {
        self.time_global as f32 * 0.001
    }

    fn to_world(&self, local: &[f32]) -> [f32; 3] {
        let m = &self.xform;
        let mut out = [0.0f32; 3];
        for i in 0..3 {
            out[i] = m[i] * local[0] + m[3 + i] * local[1] + m[6 + i] * local[2] + m[9 + i];
        }
        out
    }

    /// Returns the middle of its collision form (`CGameObject::Center`), or a
    /// mincer's own position.
    pub fn centre(&self) -> [f32; 3] {
        if self.settings.kind == ZoneKind::Mincer {
            return self.position(); // CMincer::Center: its position
        }
        self.to_world(&self.sphere_centre)
    }

    /// `CCF_Shape::Contact`: returns whether an object's sphere touches the zone's
    /// shapes.
    pub fn contact(&self, centre: &[f32; 3], radius: f32) -> bool {
        for s in &self.shapes {
            if s.kind == SpawnShapeType::Sphere {
                let c = self.to_world(&s.sphere);
                if distance(&c, centre) <= radius + s.sphere[3] {
                    return true;
                }
                continue;
            }
            // A box: the sphere's centre against each pair of faces (the planes
            // `CCF_Shape::Contact` builds).
            let m = &s.box_matrix;
            let c = self.to_world(&m[9..]);
            let mut outside = false;
            let mut a = 0;
            while a < 3 && !outside {
                let axis: [f32; 3] = std::array::from_fn(|i| {
                    self.xform[i] * m[a * 3]
                        + self.xform[3 + i] * m[a * 3 + 1]
                        + self.xform[6 + i] * m[a * 3 + 2]
                });
                let len = length(&axis);
                if len <= 0.0 {
                    outside = true;
                    break;
                }
                let mut along = 0.0f32;
                for i in 0..3 {
                    along += (centre[i] - c[i]) * axis[i] / len;
                }
                if along.abs() - len * 0.5 > radius {
                    outside = true;
                }
                a += 1;
            }
            if !outside {
                return true;
            }
        }
        false
    }

    /// Returns 1 at the middle, down to 0 at the effective radius (the
    /// attenuation).
    pub fn relative_power(&self, distance: f32, nearest_shape_radius: f32) -> f32 {
        let radius = nearest_shape_radius * self.settings.effective_radius;
        let k = distance / radius;
        let power = if radius < distance {
            0.0
        } else {
            1.0 - self.settings.attenuation * k * k
        };
        if power < 0.0 { 0.0 } else { power }
    }

    pub fn power(&self, distance: f32, nearest_shape_radius: f32) -> f32 {
        self.max_power * self.relative_power(distance, nearest_shape_radius)
    }

    /// `CCustomZone::CalcDistanceTo`: returns the distance to the nearest shape's
    /// centre, and that shape's size.
    pub fn distance_to(&self, point: &[f32; 3]) -> (f32, f32) {
        if self.shapes.len() == 1 {
            return (distance(point, &self.position()), self.sphere_radius);
        }
        let mut nearest: Option<&SpawnShape> = None;
        let mut best = 1e30f32;
        for s in &self.shapes {
            let c = self.to_world(if s.kind == SpawnShapeType::Sphere {
                &s.sphere[..]
            } else {
                &s.box_matrix[9..]
            });
            let d = distance(point, &c);
            if d < best {
                best = d;
                nearest = Some(s);
            }
        }
        let Some(nearest) = nearest else {
            // No shapes, or none at a finite distance: the zone's own sphere.
            return (distance(point, &self.position()), self.sphere_radius);
        };
        let m = &nearest.box_matrix;
        let radius = if nearest.kind == SpawnShapeType::Sphere {
            nearest.sphere[3]
        } else {
            max_f32(
                max_f32(length(&m[0..3]), length(&m[3..6])),
                length(&m[6..9]),
            )
        };
        (best, radius)
    }

    fn nearest_shape_radius(&self) -> f32 {
        // `CRadioactiveZone::nearest_shape_radius`.
        if self.shapes.len() == 1 {
            return self.sphere_radius;
        }
        if self.shapes[0].kind == SpawnShapeType::Sphere {
            self.shapes[0].sphere[3]
        } else {
            self.sphere_radius
        }
    }

    /// `CMincer::ThrowInCenter`: returns the whirlwind's centre (its own position
    /// raised) at its own height.
    fn throw_in_centre(&self) -> [f32; 3] {
        self.position()
    }

    fn blowout_radius_percent(&self, info: &Info) -> f32 {
        if info.object.actor {
            self.settings.actor_blowout_radius_percent
        } else {
            self.settings.blowout_radius_percent
        }
    }

    fn crossed(&self, mark: u32) -> bool {
        mark >= self.previous_state_time as u32 && mark < self.state_time as u32
    }

    // ---- The frame ----

    /// Runs one frame: `dt` seconds, the objects near the zone (the ones touching
    /// it count) and the camera (for the wind and the effector). What happens goes
    /// into `out`, which is cleared first.
    pub fn update(
        &mut self,
        dt: f32,
        nearby: &[ZoneObject],
        camera: &[f32; 3],
        out: &mut ZoneFrame,
    ) {
        out.clear();
        self.ms_remainder += max_f32(dt, 0.0) * 1000.0;
        let dt_ms = f32_to_u32(self.ms_remainder);
        self.ms_remainder -= dt_ms as f32;
        self.time_global = self.time_global.wrapping_add(u64::from(dt_ms));
        self.frame_scale = dt_ms as f32 / REFERENCE_FRAME_MS;
        self.frame_number = self.frame_number.wrapping_add(1);

        // `CCustomZone::shedule_Update`.
        self.active = false;
        if self.enabled() {
            let centre = self.to_world(&self.sphere_centre);
            // `feel_touch_update`: what touches the zone now.
            let mut touching: Vec<&ZoneObject> = Vec::new();
            for o in nearby {
                let dx = o.centre[0] - centre[0];
                let dy = o.centre[1] - centre[1];
                let dz = o.centre[2] - centre[2];
                let reach = self.sphere_radius + o.radius;
                if dx * dx + dy * dy + dz * dz > reach * reach {
                    continue;
                }
                if self.settings.kind == ZoneKind::Radioactive && !o.actor {
                    continue; // CRadioactiveZone::feel_touch_contact: the actor only
                }
                if self.settings.kind == ZoneKind::Mincer && !o.physics {
                    continue;
                }
                if self.contact(&o.centre, o.radius) {
                    touching.push(o);
                }
            }
            let mut inside = std::mem::take(&mut self.inside);
            let mut i = 0;
            while i < inside.len() {
                match touching.iter().position(|o| o.id == inside[i].id) {
                    None => {
                        self.exit(&inside[i], out);
                        inside.remove(i);
                    }
                    Some(found) => {
                        inside[i].object = *touching[found];
                        touching.remove(found);
                        i += 1;
                    }
                }
            }
            for o in touching {
                // `feel_touch_new`.
                let non_alive = !(o.creature && o.alive);
                let small = o.radius < SMALL_OBJECT_RADIUS;
                let mut info = Info {
                    id: o.id,
                    object: *o,
                    time_in_zone: 0,
                    small,
                    non_alive,
                    ignore: (small && self.settings.ignore_small)
                        || (non_alive && self.settings.ignore_non_alive)
                        || (o.artefact && self.settings.ignore_artefacts),
                    time_affected: self.time(),
                    tele: false,
                    torn: false,
                };
                self.enter(&mut info, out);
                inside.push(info);
            }

            for info in &mut inside {
                info.time_in_zone = info.time_in_zone.wrapping_add(dt_ms);
                let t = info.time_in_zone as i32;
                if ((!info.small
                    && self.settings.disable_hit_time != -1
                    && t > self.settings.disable_hit_time)
                    || (info.small
                        && self.settings.disable_hit_time_small != -1
                        && t > self.settings.disable_hit_time_small))
                    && info.non_alive
                {
                    info.ignore = true;
                }
                if self.settings.disable_idle_time != -1
                    && t > self.settings.disable_idle_time
                    && t.wrapping_sub(dt_ms as i32) <= self.settings.disable_idle_time
                    && info.non_alive
                {
                    self.play_object_idle(info, false, out);
                }
                if !info.ignore {
                    self.active = true;
                }
            }
            self.inside = inside;

            if self.state == ZoneState::Idle {
                self.check_for_awaking(out);
            }
            if self.settings.kind != ZoneKind::NoGravity {
                // `CNoGravityZone::UpdateWorkload` has no states.
                self.update_workload(dt_ms, camera, out);
            }
        } else if self.settings.kind == ZoneKind::Campfire && self.turn_time != 0 {
            self.update_workload(dt_ms, camera, out); // CZoneCampfire::shedule_Update: fading out
        }

        self.update_on_off(out);
    }

    fn update_workload(&mut self, dt: u32, camera: &[f32; 3], out: &mut ZoneFrame) {
        self.previous_state_time = self.state_time;
        self.state_time = self.state_time.wrapping_add(dt as i32);

        if self.enabled() {
            match self.state {
                ZoneState::Idle => {
                    self.idle_state(dt, out);
                }
                ZoneState::Awaking => {
                    if self.state_time >= self.settings.state_time[1] {
                        self.switch(ZoneState::Blowout, out);
                    }
                }
                ZoneState::Blowout => {
                    self.blowout_state(out);
                }
                ZoneState::Accumulate => {
                    self.accumulate_state(out);
                }
                ZoneState::Disabled => {}
            }

            let p = [camera[0], camera[1] - 0.9, camera[2]];
            self.distance_to_camera = self.distance_to(&p).0;

            if self.settings.secondary_hit
                && self.state != ZoneState::Idle
                && self.state != ZoneState::Disabled
            {
                self.update_secondary_hit(out);
            }
        }

        // `CZoneCampfire::UpdateWorkload`: the fade's end.
        if self.settings.kind == ZoneKind::Campfire
            && self.turn_time != 0
            && self.turn_time <= self.time_global
        {
            self.turn_time = 0;
            out.idle_changed = true;
        }
    }

    fn update_on_off(&mut self, out: &mut ZoneFrame) {
        if !self.use_on_off {
            return;
        }
        let t = self.time_global.wrapping_add(u64::from(self.time_shift))
            % (u64::from(self.time_to_enable) + u64::from(self.time_to_disable));
        let on = t < u64::from(self.time_to_enable);
        if self.state == ZoneState::Disabled && on {
            self.switch(ZoneState::Idle, out); // GoEnabledState
        } else if self.state == ZoneState::Idle && !on {
            self.switch(ZoneState::Disabled, out); // GoDisabledState
        }
    }

    fn check_for_awaking(&mut self, out: &mut ZoneFrame) {
        if self.settings.kind == ZoneKind::Hairs {
            // `CHairsZone::CheckForAwaking`: something alive moving fast enough.
            if self.inside.iter().any(|info| {
                info.object.creature && info.object.speed > self.settings.min_speed_to_react
            }) {
                self.switch(ZoneState::Awaking, out);
            }
            return;
        }
        if self.active && self.state == ZoneState::Idle {
            self.switch(ZoneState::Awaking, out);
        }
    }

    fn switch(&mut self, new_state: ZoneState, out: &mut ZoneFrame) {
        let old = self.state;
        let visual = self.settings.kind == ZoneKind::Hairs || self.settings.kind == ZoneKind::Ameba;
        if visual && old == ZoneState::Blowout && new_state != ZoneState::Blowout {
            out.animation = self.startup_animation.clone(); // CVisualZone::SwitchZoneState
        }

        if self.settings.kind == ZoneKind::Mincer {
            // `CMincer::OnStateSwitch`: everything in it is caught up at the blowout, and
            // let go after it.
            if old != ZoneState::Blowout && new_state == ZoneState::Blowout {
                let mut target = self.centre();
                target[1] += self.settings.tele_height;
                for info in &mut self.inside {
                    if info.object.physics {
                        out.lifts.push(ZoneLift {
                            kind: ZoneLiftKind::Raise,
                            id: info.id,
                            target,
                            strength: self.settings.throw_in_impulse,
                            time: 100_000,
                            ..ZoneLift::default()
                        });
                        info.tele = true;
                    }
                }
            }
            if old == ZoneState::Blowout && new_state != ZoneState::Blowout {
                for info in &mut self.inside {
                    if info.tele {
                        out.lifts.push(ZoneLift {
                            kind: ZoneLiftKind::Release,
                            id: info.id,
                            ..ZoneLift::default()
                        });
                        info.tele = false;
                    }
                }
            }
        }

        // `CCustomZone::OnStateSwitch`.
        if new_state == ZoneState::Disabled && old != ZoneState::Disabled {
            // `Disable` and `GoDisabledState`: what's inside is let go.
            for info in &self.inside {
                self.exit(info, out);
            }
            self.inside.clear();
            self.wind_active = false;
            out.idle_changed = true;
        } else if new_state != ZoneState::Disabled && old == ZoneState::Disabled {
            out.idle_changed = true; // Enable: its idle particles and sound again
        }
        if new_state == ZoneState::Accumulate
            && (!self.settings.accum_particles.is_empty() || !self.settings.accum_sound.is_empty())
        {
            out.effects.push(ZoneEffect {
                particles: self.settings.accum_particles.clone(),
                sound: self.settings.accum_sound.clone(),
                position: self.position(),
                object: 0,
            });
        }
        if new_state == ZoneState::Awaking
            && (!self.settings.awake_particles.is_empty() || !self.settings.awake_sound.is_empty())
        {
            out.effects.push(ZoneEffect {
                particles: self.settings.awake_particles.clone(),
                sound: self.settings.awake_sound.clone(),
                position: self.position(),
                object: 0,
            });
        }
        self.state = new_state;
        self.previous_state_time = 0;
        self.state_time = 0;
        out.state_changed = true;
    }

    fn idle_state(&mut self, dt: u32, out: &mut ZoneFrame) -> bool {
        if self.settings.kind != ZoneKind::Mincer {
            return false;
        }
        // `CBaseGraviZone::IdleState`: now and then what lies in it floats up for a
        // while.
        let settings = &self.settings;
        self.tele_time = self.tele_time.wrapping_add(dt);
        if self.tele_time > settings.time_to_tele {
            for info in &mut self.inside {
                if info.tele && info.object.physics {
                    out.lifts.push(ZoneLift {
                        kind: ZoneLiftKind::Release,
                        id: info.id,
                        ..ZoneLift::default()
                    });
                    info.tele = false;
                    let p = by_size(
                        &settings.tele_particles_small,
                        &settings.tele_particles_big,
                        info.object.radius,
                    );
                    if !p.is_empty() {
                        out.object_particles.push(ZoneObjectParticles {
                            id: info.id,
                            particles: p.to_string(),
                            start: false,
                        });
                    }
                }
            }
        }
        if self.tele_time > settings.time_to_tele.wrapping_add(settings.tele_pause) {
            self.tele_time = 0;
            for info in &mut self.inside {
                if !info.tele && info.object.physics && !(info.object.creature && info.object.alive)
                {
                    let mut target = info.object.position;
                    target[1] += settings.tele_height;
                    out.lifts.push(ZoneLift {
                        kind: ZoneLiftKind::Raise,
                        id: info.id,
                        target,
                        strength: 0.1,
                        time: settings.time_to_tele,
                        ..ZoneLift::default()
                    });
                    info.tele = true;
                    let p = by_size(
                        &settings.tele_particles_small,
                        &settings.tele_particles_big,
                        info.object.radius,
                    );
                    if !p.is_empty() {
                        out.object_particles.push(ZoneObjectParticles {
                            id: info.id,
                            particles: p.to_string(),
                            start: true,
                        });
                    }
                }
            }
        }
        false
    }

    /// `CCustomZone::BlowoutState`.
    fn blowout_base(&mut self, out: &mut ZoneFrame) -> bool {
        if self.state_time >= self.settings.state_time[2] {
            self.switch(ZoneState::Accumulate, out);
            if self.settings.blowout_once {
                self.switch(ZoneState::Disabled, out);
            }
            return true;
        }
        false
    }

    fn blowout_state(&mut self, out: &mut ZoneFrame) -> bool {
        match self.settings.kind {
            ZoneKind::Custom => self.blowout_base(out),
            ZoneKind::MosquitoBald | ZoneKind::Torrid | ZoneKind::Campfire => {
                let result = self.blowout_base(out);
                if !result {
                    self.last_blowout_update = false;
                    self.update_blowout(out);
                } else if !self.last_blowout_update {
                    self.last_blowout_update = true;
                    self.update_blowout(out);
                }
                result
            }
            ZoneKind::Radioactive | ZoneKind::Hairs => {
                let result = self.blowout_base(out);
                if !result {
                    self.update_blowout(out);
                }
                result
            }
            ZoneKind::Ameba => {
                let result = self.blowout_base(out);
                if !result {
                    self.update_blowout(out);
                }
                let mut inside = std::mem::take(&mut self.inside);
                for info in &mut inside {
                    self.affect(info, out);
                }
                self.inside = inside;
                // `CAmebaZone::PhTune`: the creatures inside its effective radius wade through
                // it.
                if self.state == ZoneState::Blowout {
                    let p = self.to_world(&self.sphere_centre);
                    for info in &self.inside {
                        if info.object.creature {
                            let dx = p[0] - info.object.position[0];
                            // Sic: `CAmebaZone::distance_to_center`.
                            let d = (dx * dx + dx * dx).sqrt();
                            if d < self.settings.effective_radius * self.settings.effective_radius {
                                out.speed_limits.push(ZoneSpeedLimit {
                                    id: info.id,
                                    speed: self.settings.max_velocity_in_zone,
                                });
                            }
                        }
                    }
                }
                result
            }
            ZoneKind::Mincer => {
                // `CBaseGraviZone::BlowoutState`, then `CMincer`'s: at the explosion, what it
                // holds is thrown out.
                let result = self.blowout_base(out);
                self.update_blowout(out);
                self.affect_objects(out);
                if self.crossed(self.settings.blowout_explosion_time) {
                    let c = self.centre();
                    let settings = &self.settings;
                    for info in &mut self.inside {
                        if info.tele {
                            let mut d = [
                                info.object.centre[0] - c[0],
                                0.0,
                                info.object.centre[2] - c[2],
                            ];
                            let l = length(&d);
                            if l > 0.001 {
                                for v in &mut d {
                                    *v /= l;
                                }
                            } else {
                                d = random_direction();
                            }
                            d[1] = 0.5;
                            out.lifts.push(ZoneLift {
                                kind: ZoneLiftKind::Throw,
                                id: info.id,
                                direction: d,
                                impulse: settings.throw_out_impulse,
                                ..ZoneLift::default()
                            });
                            info.tele = false;
                            // `CMincer::NotificateDestroy`: the body is torn apart.
                            if info.object.creature && !info.object.alive && !info.torn {
                                info.torn = true;
                                let mut position = c;
                                position[1] += settings.tele_height;
                                out.effects.push(ZoneEffect {
                                    particles: settings.torn_particles.clone(),
                                    sound: settings.tearing_sound.clone(),
                                    position,
                                    object: info.id,
                                });
                            }
                        }
                    }
                }
                result
            }
            ZoneKind::NoGravity => false,
        }
    }

    fn accumulate_state(&mut self, out: &mut ZoneFrame) -> bool {
        if self.state_time >= self.settings.state_time[3] {
            self.switch(
                if self.active {
                    ZoneState::Blowout
                } else {
                    ZoneState::Idle
                },
                out,
            );
            return true;
        }
        false
    }

    fn update_blowout(&mut self, out: &mut ZoneFrame) {
        if self.crossed(self.settings.blowout_particles_time)
            && !self.settings.blowout_particles.is_empty()
        {
            out.effects.push(ZoneEffect {
                particles: self.settings.blowout_particles.clone(),
                sound: String::new(),
                position: self.position(),
                object: 0,
            });
        }
        if self.crossed(self.settings.blowout_light_time)
            && self.settings.blowout_light
            && self.settings.light_time > 0.0
        {
            self.light_time_left = self.time_global as f32 + self.settings.light_time * 1000.0;
            out.blowout_light_started = true;
        }
        if self.crossed(self.settings.blowout_sound_time) && !self.settings.blowout_sound.is_empty()
        {
            out.effects.push(ZoneEffect {
                particles: String::new(),
                sound: self.settings.blowout_sound.clone(),
                position: self.position(),
                object: 0,
            });
        }
        if self.settings.blowout_wind
            && self.crossed(self.settings.wind_time_start)
            && self.distance_to_camera <= 4.0 * self.radius()
        {
            self.wind_active = true;
        }
        self.update_wind(out);
        if self.crossed(self.settings.blowout_explosion_time) {
            self.affect_objects(out);
            self.born_artefact(out);
        }
        // `CVisualZone::UpdateBlowout`: the model lashes out.
        if self.settings.kind == ZoneKind::Hairs || self.settings.kind == ZoneKind::Ameba {
            if self.crossed(self.settings.attack_animation_start) {
                out.animation = self.attack_animation.clone();
            }
            if self.crossed(self.settings.attack_animation_end) {
                out.animation = self.startup_animation.clone();
            }
        }
    }

    fn update_wind(&mut self, out: &mut ZoneFrame) {
        if !self.wind_active {
            return;
        }
        let s = &self.settings;
        let t = self.state_time.max(0) as u32;
        if self.distance_to_camera > 4.0 * self.sphere_radius || s.wind_time_end < t {
            self.wind_active = false;
            out.wind_stopped = true;
            return;
        }
        // How far the wind has gone from the weather's toward the blowout's power.
        if s.wind_time_peak > t {
            out.wind = 1.0
                - s.wind_time_peak.wrapping_sub(t.min(s.wind_time_peak)) as f32
                    / s.wind_time_peak.wrapping_sub(s.wind_time_start) as f32;
        } else {
            out.wind = 1.0
                - t.wrapping_sub(s.wind_time_peak) as f32
                    / s.wind_time_end.wrapping_sub(s.wind_time_peak) as f32;
        }
        out.wind = clamp_f32(out.wind, 0.0, 1.0);
    }

    fn affect_objects(&mut self, out: &mut ZoneFrame) {
        if self.affect_frame == self.frame_number {
            return;
        }
        self.affect_frame = self.frame_number;
        let mut inside = std::mem::take(&mut self.inside);
        for info in &mut inside {
            self.affect(info, out);
        }
        self.inside = inside;
    }

    fn affect(&self, info: &mut Info, out: &mut ZoneFrame) {
        let mut p = self.to_world(&self.sphere_centre);
        let s = &self.settings;
        match s.kind {
            ZoneKind::MosquitoBald | ZoneKind::Torrid | ZoneKind::Campfire => {
                // `CMosquitoBald::Affect`.
                if info.ignore {
                    return;
                }
                let dir = random_hit_direction();
                let dist = distance(&info.object.position, &p) - info.object.radius;
                let power = self.power(if dist > 0.0 { dist } else { 0.0 }, self.radius());
                let impulse = s.hit_impulse_scale * power * info.object.mass;
                if power > 0.01 {
                    add_hit(info, &dir, power, impulse, s.hit_type, out);
                    self.play_hit(info, out);
                }
            }
            ZoneKind::Radioactive => {
                // `CRadioactiveZone::Affect`: a dose for each tenth of a second gone by (at
                // most three).
                let one = 0.1f32;
                let tg = self.time();
                if info.time_affected + one > tg {
                    return;
                }
                info.time_affected = clamp_f32(info.time_affected, tg - one * 3.0, tg);
                let power = self.power(
                    distance(&info.object.position, &p),
                    self.nearest_shape_radius(),
                );
                if power < EPS {
                    info.time_affected = tg;
                    return;
                }
                let dir = [0.0f32; 3];
                while info.time_affected + one < tg {
                    add_hit(info, &dir, power * one, 0.0, s.hit_type, out);
                    info.time_affected += one;
                }
            }
            ZoneKind::Hairs => {
                // `CHairsZone::Affect`: by the distance across the ground.
                if info.ignore {
                    return;
                }
                let dir = random_hit_direction();
                p[1] = info.object.position[1];
                let power = self.power(distance(&info.object.position, &p), self.radius());
                let impulse = s.hit_impulse_scale * power * info.object.mass;
                if power > 0.01 {
                    add_hit(info, &dir, power, impulse, s.hit_type, out);
                    self.play_hit(info, out);
                }
            }
            ZoneKind::Ameba => {
                if info.ignore {
                    return;
                }
                let dir = random_hit_direction();
                let dx = p[0] - info.object.position[0];
                // Sic: `CAmebaZone::distance_to_center`.
                let d = (dx * dx + dx * dx).sqrt();
                let frame = self.frame_scale;
                let power = self.power(d, s.effective_radius) * frame;
                let impulse = s.hit_impulse_scale * power * info.object.mass;
                if power > 0.01 * frame {
                    add_hit(info, &dir, power, impulse, s.hit_type, out);
                    self.play_hit(info, out);
                }
            }
            ZoneKind::Mincer => self.gravi_affect(info, out),
            ZoneKind::Custom | ZoneKind::NoGravity => {}
        }
    }

    /// `CBaseGraviZone::Affect`.
    fn gravi_affect(&self, info: &Info, out: &mut ZoneFrame) {
        let centre = self.throw_in_centre();
        let mut dir = [
            centre[0] - info.object.centre[0],
            centre[1] - info.object.centre[1],
            centre[2] - info.object.centre[2],
        ];
        let dist = length(&dir);
        let dist_to_radius = dist / self.radius();
        if dist > 0.000_001 {
            for v in &mut dir {
                *v /= dist;
            }
        } else {
            dir = [0.0, 1.0, 0.0];
        }
        if dist_to_radius > self.blowout_radius_percent(info) {
            self.gravi_pull(info, &dir, dist, out);
            return;
        }
        if !self.crossed(self.settings.blowout_explosion_time) {
            self.gravi_pull(
                info,
                &dir,
                self.blowout_radius_percent(info) * self.radius(),
                out,
            );
            return;
        }
        // `AffectThrow`: the explosion.
        let power = self.power(dist, self.radius());
        let impulse = self.settings.hit_impulse_scale * power * info.object.mass;
        if power > 0.01 {
            add_hit(info, &dir, power, impulse, self.settings.hit_type, out);
            self.play_hit(info, out);
        }
    }

    fn gravi_pull(&self, info: &Info, direction: &[f32; 3], distance: f32, out: &mut ZoneFrame) {
        if info.object.creature && info.object.alive {
            // `CMincer::AffectPullAlife`: the creatures other than the actor are hurt while
            // pulled in.
            if !info.object.actor {
                let power = self.power(distance, self.radius()) * self.frame_scale;
                if power > 0.0 {
                    add_hit(info, direction, power, 0.0, self.settings.hit_type, out);
                }
            }
            // `CBaseGraviZone::AffectPullAlife`.
            let rel = self.relative_power(distance, self.radius());
            out.pulls.push(ZonePull {
                id: info.id,
                direction: *direction,
                velocity: self.settings.throw_in_impulse_alive * rel * rel * rel * rel * rel,
                impulse: 0.0,
            });
            return;
        }
        if !info.object.physics {
            return;
        }
        // `AffectPullDead`.
        out.pulls.push(ZonePull {
            id: info.id,
            direction: *direction,
            velocity: 0.0,
            impulse: distance * self.settings.throw_in_impulse * info.object.mass / 100.0
                * self.frame_scale,
        });
    }

    fn update_secondary_hit(&self, out: &mut ZoneFrame) {
        let s = &self.settings;
        if s.kind != ZoneKind::MosquitoBald
            && s.kind != ZoneKind::Torrid
            && s.kind != ZoneKind::Campfire
        {
            return;
        }
        let p = self.to_world(&self.sphere_centre);
        for info in &self.inside {
            if info.ignore {
                // Sic: `CMosquitoBald::UpdateSecondaryHit` stops at the first one it ignores.
                return;
            }
            let dir = random_hit_direction();
            let dist = distance(&info.object.position, &p) - info.object.radius;
            let power = s.secondary_hit_power
                * self.relative_power(if dist > 0.0 { dist } else { 0.0 }, self.radius())
                * self.frame_scale;
            if power < 0.0 {
                return;
            }
            add_hit(
                info,
                &dir,
                power,
                s.hit_impulse_scale * power * info.object.mass,
                s.hit_type,
                out,
            );
        }
    }

    fn born_artefact(&mut self, out: &mut ZoneFrame) {
        if !self.settings.spawn_artefacts || self.prefetched.is_empty() {
            return;
        }
        if random_float(0.0, 1.0) > self.settings.artefact_spawn_probability {
            return;
        }
        let section = self.prefetched.pop().unwrap_or_default();
        // `ThrowOutArtefact`: from its position, raised, in a random direction.
        let mut position = self.position();
        position[1] += self.settings.artefact_spawn_height;
        let direction = random_direction();
        out.artefacts.push(ZoneArtefact {
            section,
            position,
            direction,
            impulse: self.settings.throw_out_power,
            particles: self.settings.artefact_spawn_particles.clone(),
            sound: self.settings.artefact_born_sound.clone(),
        });
        // The next one waits (`PrefetchArtefacts`).
        let pick = random_float(0.0, 1.0 - EPS_L);
        let mut threshold = 0.0f32;
        for candidate in &self.settings.artefacts {
            threshold += candidate.1;
            if pick < threshold {
                self.prefetched.push(candidate.0.clone());
                break;
            }
        }
    }

    fn play_hit(&self, info: &Info, out: &mut ZoneFrame) {
        let s = &self.settings;
        let particles = by_size(
            &s.hit_particles_small,
            &s.hit_particles_big,
            info.object.radius,
        );
        if !s.hit_sound.is_empty() || !particles.is_empty() {
            out.effects.push(ZoneEffect {
                particles: particles.to_string(),
                sound: s.hit_sound.clone(),
                position: info.object.centre,
                object: info.id,
            });
        }
    }

    fn play_entrance(&self, info: &Info, out: &mut ZoneFrame) {
        let s = &self.settings;
        let particles = by_size(
            &s.entrance_particles_small,
            &s.entrance_particles_big,
            info.object.radius,
        );
        if !s.entrance_sound.is_empty() || !particles.is_empty() {
            out.effects.push(ZoneEffect {
                particles: particles.to_string(),
                sound: s.entrance_sound.clone(),
                position: info.object.centre,
                object: info.id,
            });
        }
        if info.object.bolt && !s.bolt_entrance_particles.is_empty() {
            out.effects.push(ZoneEffect {
                particles: s.bolt_entrance_particles.clone(),
                sound: String::new(),
                position: self.to_world(&self.sphere_centre),
                object: 0,
            });
        }
    }

    fn play_object_idle(&self, info: &Info, start: bool, out: &mut ZoneFrame) {
        let s = &self.settings;
        if !start && s.idle_object_particles_dont_stop && !info.object.actor {
            return;
        }
        let p = by_size(
            &s.idle_object_particles_small,
            &s.idle_object_particles_big,
            info.object.radius,
        );
        if !p.is_empty() {
            out.object_particles.push(ZoneObjectParticles {
                id: info.id,
                particles: p.to_string(),
                start,
            });
        }
    }

    fn enter(&self, info: &mut Info, out: &mut ZoneFrame) {
        out.entered.push(info.id);
        if self.settings.kind == ZoneKind::NoGravity && info.object.physics {
            out.gravity.push(ZoneGravity {
                id: info.id,
                on: false,
            });
        }
        if self.enabled() {
            self.play_entrance(info, out);
            self.play_object_idle(info, true, out);
        }
        // `CMincer::feel_touch_new`: caught up if it comes in during the blowout.
        if self.settings.kind == ZoneKind::Mincer
            && self.state == ZoneState::Blowout
            && self.settings.blowout_explosion_time > self.state_time as u32
            && info.object.physics
        {
            let mut target = self.centre();
            target[1] += self.settings.tele_height;
            out.lifts.push(ZoneLift {
                kind: ZoneLiftKind::Raise,
                id: info.id,
                target,
                strength: self.settings.throw_in_impulse,
                time: 100_000,
                ..ZoneLift::default()
            });
            info.tele = true;
        }
    }

    fn exit(&self, info: &Info, out: &mut ZoneFrame) {
        out.left.push(info.id);
        self.play_object_idle(info, false, out);
        if self.settings.kind == ZoneKind::NoGravity && info.object.physics {
            out.gravity.push(ZoneGravity {
                id: info.id,
                on: true,
            });
        }
        if info.tele {
            out.lifts.push(ZoneLift {
                kind: ZoneLiftKind::Release,
                id: info.id,
                ..ZoneLift::default()
            });
        }
    }

    // ---- What the front end shows ----

    /// A bullet went through it (`CCustomZone::Hit`): its entrance particles and
    /// sound there.
    pub fn bullet_hit(&self, point: &[f32; 3], out: &mut ZoneFrame) {
        let s = &self.settings;
        if s.entrance_sound.is_empty() && s.entrance_particles_small.is_empty() {
            return;
        }
        out.effects.push(ZoneEffect {
            particles: s.entrance_particles_small.clone(),
            sound: s.entrance_sound.clone(),
            position: *point,
            object: 0,
        });
    }

    /// Returns the flash at a blowout: the colour (already faded) and range, at
    /// `position()` plus its height. Returns `None` if it's out.
    pub fn blowout_light(&self) -> Option<([f32; 3], f32)> {
        let s = &self.settings;
        let now = self.time_global as f32;
        if !s.blowout_light || s.light_time <= 0.0 || self.light_time_left <= now {
            return None;
        }
        let len = s.light_time * 1000.0;
        let left = clamp_f32(self.light_time_left - now, 0.0, len);
        let scale = (left / len + EPS_L).powf(0.15);
        Some((
            [
                s.light_color[0] * scale,
                s.light_color[1] * scale,
                s.light_color[2] * scale,
            ],
            s.light_range * scale,
        ))
    }

    /// Returns the idle light's range this frame (its colour comes from its light
    /// animation) and its height, or `None` if it has none or it's off. A range is
    /// drawn each time one is asked for.
    pub fn idle_light(&self) -> Option<(f32, f32)> {
        let s = &self.settings;
        if !s.idle_light {
            return None;
        }
        let fading_out =
            s.kind == ZoneKind::Campfire && !self.turned_on && self.turn_time > self.time_global;
        if !self.enabled() && !fading_out {
            return None;
        }
        let mut range = s.idle_light_range + s.idle_light_range_delta * random_float(-1.0, 1.0);
        if s.kind == ZoneKind::Campfire {
            range *= self.campfire_fade();
        }
        (range > 0.0).then_some((range, s.idle_light_height))
    }

    /// Returns how much the camera's effector shows, from 0 (off) to 1, less the
    /// outfit's protection from the zone's hit type.
    pub fn effector_factor(&self, camera: &[f32; 3], protection: f32) -> f32 {
        let s = &self.settings;
        if s.postprocess_file.is_empty() || !self.enabled() {
            return 0.0;
        }
        let p = [camera[0], camera[1] - 0.9, camera[2]];
        let (dist, radius) = self.distance_to(&p);
        let min_r = radius * s.postprocess_radius_min;
        let max_r = radius * s.postprocess_radius_max;
        if dist >= max_r || max_r <= min_r {
            return 0.0;
        }
        clamp_f32((max_r - dist) / (max_r - min_r) - protection, 0.01, 1.0)
    }

    /// Campfires: lit (by scripts), fading in over three seconds.
    pub fn turn_on(&mut self, out: &mut ZoneFrame) {
        if self.settings.kind != ZoneKind::Campfire {
            return;
        }
        out.clear();
        self.turn_time = self.time_global.wrapping_add(u64::from(CAMPFIRE_FADE));
        self.turned_on = true;
        if !self.settings.enabling_particles.is_empty() {
            out.effects.push(ZoneEffect {
                particles: self.settings.enabling_particles.clone(),
                sound: String::new(),
                position: self.position(),
                object: 0,
            });
        }
        if self.state == ZoneState::Disabled {
            self.switch(ZoneState::Idle, out);
        }
        out.idle_changed = true;
    }

    /// Campfires: put out, fading over three seconds.
    pub fn turn_off(&mut self, out: &mut ZoneFrame) {
        if self.settings.kind != ZoneKind::Campfire {
            return;
        }
        out.clear();
        self.turn_time = self.time_global.wrapping_add(u64::from(CAMPFIRE_FADE));
        self.turned_on = false;
        if self.state != ZoneState::Disabled {
            self.switch(ZoneState::Disabled, out);
        }
        out.idle_changed = true;
    }

    /// Scripts switch the zone on or off (`enable_anomaly` / `disable_anomaly`).
    pub fn set_enabled(&mut self, enabled: bool, out: &mut ZoneFrame) {
        out.clear();
        if enabled && self.state == ZoneState::Disabled {
            self.switch(ZoneState::Idle, out);
        } else if !enabled && self.state != ZoneState::Disabled {
            self.switch(ZoneState::Disabled, out);
        }
    }

    /// Scripts set the zone's power (`set_anomaly_power`).
    pub fn set_max_power(&mut self, power: f32) {
        self.max_power = power;
    }

    /// Moves the zone (`CTorridZone` along its motion).
    pub fn set_position(&mut self, position: [f32; 3]) {
        self.xform[9..12].copy_from_slice(&position);
    }

    /// Returns, while a campfire is fading in or out, 0..1 (1 for fully lit).
    pub fn campfire_fade(&self) -> f32 {
        if self.turn_time > self.time_global {
            let k = (self.turn_time - self.time_global) as f32 / CAMPFIRE_FADE as f32;
            return if self.turned_on { 1.0 - k } else { k };
        }
        if self.turned_on { 1.0 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::combat::seed_game_random;
    use crate::game::server_entities::read_zone_spawn_state;
    use crate::ini::NoFiles;

    const LTX: &str = concat!(
        "[pp_electra]\npp_eff_name = electra.ppe\nradius_min = 0.5\nradius_max = 2\n",
        "[zone_mine_electric]\nclass = ZS_MBALD\nhit_impulse_scale = 0.5\neffective_radius = 1.0\nmax_start_power = 1.0\nattenuation = 1\n",
        "idle_particles = anomaly2\\electra_idle\nblowout_particles = anomaly2\\electra2_blast\nblowout_sound = anomaly\\electra_blast1\n",
        "hit_sound = anomaly\\electra_hit\nhit_big_particles = anomaly2\\electra_damage\nentrance_sound = anomaly\\electra_hit\n",
        "blowout_light = on\nlight_color = 0.8,0.9,1\nlight_range = 30\nlight_time = 1\nlight_height = 1.5\nidle_light = off\n",
        "hit_type = shock\ndisable_time = 50\ndisable_time_small = 500\ndisable_idle_time = 100\nawaking_time = 100\nblowout_time = 100\n",
        "accamulate_time = 1500\nignore_nonalive = false\nignore_small = false\nignore_artefacts = true\nblowout_wind = off\npostprocess = pp_electra\n",
        "[zone_field_radioactive]\nclass = ZS_RADIO\nhit_impulse_scale = .01\neffective_radius = 1\nmax_start_power = 0.02\nattenuation = 0.5\n",
        "hit_type = radiation\ndisable_time = -1\ndisable_time_small = -1\ndisable_idle_time = -1\nignore_nonalive = true\nignore_small = false\n",
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nawaking_time = 100\nblowout_time = 100\naccamulate_time = 100\nblowout_wind = off\n",
        "[zone_mine_gravitational]\nclass = ZS_MINCE\nmax_start_power = 1.6\nattenuation = 1\nhit_type = strike\nhit_impulse_scale = 0.1\n",
        "effective_radius = 1\ndisable_time = -1\ndisable_time_small = -1\ndisable_idle_time = 100\nignore_nonalive = false\nignore_small = true\n",
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nawaking_time = 50\nblowout_time = 10000\naccamulate_time = 4000\n",
        "blowout_explosion_time = 5999\nthrow_in_impulse = 4000\nthrow_out_impulse = 1500\nthrow_in_impulse_alive = 600\nthrow_in_atten = 1.2\n",
        "blowout_radius_percent = 0.6\nactor_blowout_radius_percent = 0.6\ntele_height = 10\ntime_to_tele = 7000\ntele_pause = 1000\nblowout_wind = off\n",
        "tearing_particles = anomaly2\\body_tear_00\ntorn_particles = anomaly2\\gravi_shield\nbody_tearing_sound = anomaly\\tear\n",
        "[zone_burning_fuzz]\nclass = ZS_BFUZZ\nmin_speed_to_react = 2.0\nhit_impulse_scale = 0\nmax_start_power = 0.4\nattenuation = 1\n",
        "hit_type = chemical_burn\ndisable_time = 500\ndisable_time_small = 500\ndisable_idle_time = 1000\nawaking_time = 0\nblowout_time = 1000\n",
        "accamulate_time = 5000\nattack_animation_start = 10\nattack_animation_end = 1000\nignore_nonalive = false\nignore_small = false\n",
        "ignore_artefacts = true\nblowout_light = off\nidle_light = off\nblowout_wind = off\n",
        "[campfire]\nclass = Z_CFIRE\nhit_impulse_scale = 0\neffective_radius = 1.3\nmax_start_power = 0.4\nattenuation = 1\nhit_type = light_burn\n",
        "disable_time = 10000\ndisable_time_small = -1\ndisable_idle_time = 50000\nignore_nonalive = false\nignore_small = true\nignore_artefacts = true\n",
        "blowout_light = off\nidle_light = on\nidle_light_range = 8\nidle_light_anim = koster_00\nidle_light_height = 0.7\nawaking_time = 0\n",
        "blowout_time = 1000\naccamulate_time = 0\nblowout_wind = off\ndisabled_particles = explosions\\campfire_disabled\n",
        "enabling_particles = explosions\\campfire_enabled\ndisabled_sound = ambient\\fire2\n",
    );

    /// An electric mine's state from Zaton's level.spawn (version 128).
    const MINE: [u8; 77] = [
        0xff, 0xff, 0, 0, 0, 0, 1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x3e, 0xff, 0xff, 0xff, 0,
        0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0x40, 3, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0xf0, 0x41, 0x20, 0, 0, 0, 0, 0, 0,
    ];

    fn place(o: &mut ZoneObject, x: f32, z: f32) {
        o.position = [x, 0.0, z];
        o.centre = [x, 0.9, z];
    }

    /// The C++ `TestAnomalies`, in one test, as the zones draw from the game's one
    /// stream of random numbers, seeded at the start.
    #[test]
    fn zones() {
        seed_game_random(7);

        let mut spawn = ZoneSpawnState::default();
        assert!(
            read_zone_spawn_state(&MINE, 128, ZoneEntity::Anomalous, &mut spawn),
            "an anomaly's spawn state reads"
        );
        assert!(
            spawn.shapes.len() == 1
                && spawn.shapes[0].kind == SpawnShapeType::Sphere
                && (spawn.shapes[0].sphere[3] - 2.0).abs() < 1e-6,
            "its shape (a sphere of 2 m)"
        );
        assert!(
            spawn.restrictor_type == 3
                && (spawn.offline_radius - 30.0).abs() < 1e-6
                && spawn.artefact_spawn_count == 32,
            "its restrictor type and anomaly fields"
        );
        let mut short_state = ZoneSpawnState::default();
        assert!(
            !read_zone_spawn_state(&MINE[..30], 128, ZoneEntity::Anomalous, &mut short_state),
            "a state that ends early doesn't read"
        );

        assert_eq!(
            zone_kind_of("ZS_MBALD"),
            Some((ZoneKind::MosquitoBald, ZoneEntity::Anomalous))
        );
        assert_eq!(
            zone_kind_of("Z_BFUZZ"),
            Some((ZoneKind::Hairs, ZoneEntity::Visual))
        );
        assert_eq!(zone_kind_of("O_PHYSIC"), None);

        let ini = Ini::parse(LTX, "", &NoFiles);
        let origin = [0.0f32; 3];
        let no_angles = [0.0f32; 3];
        let far = [100.0f32, 0.0, 0.0];

        let mut actor = ZoneObject {
            id: 1,
            actor: true,
            creature: true,
            alive: true,
            radius: 0.9,
            mass: 80.0,
            ..ZoneObject::default()
        };

        // An electric mine: the actor walks in, and it wakes, blows out (a shock at
        // full power) and gathers itself again.
        let mut electra = Zone::default();
        assert!(
            electra.setup(
                &ini,
                "zone_mine_electric",
                ZoneKind::MosquitoBald,
                &spawn,
                &origin,
                &no_angles
            ),
            "an electric mine is set up"
        );
        assert!(
            (electra.radius() - 2.0).abs() < 1e-6 && (electra.max_power() - 1.0).abs() < 1e-6,
            "its radius and power (max_start_power)"
        );
        place(&mut actor, 0.0, 0.0);
        let mut frame = ZoneFrame::default();
        let mut nearby = vec![actor];
        electra.update(0.01, &nearby, &far, &mut frame);
        assert!(
            frame.entered.len() == 1 && electra.state() == ZoneState::Awaking,
            "something alive inside wakes it"
        );
        assert!(
            !frame.effects.is_empty() && frame.effects[0].sound == "anomaly\\electra_hit",
            "the entrance sound"
        );
        let mut shock = 0.0f32;
        let mut saw_blast = false;
        let mut saw_light = false;
        for _ in 0..30 {
            electra.update(0.01, &nearby, &far, &mut frame);
            for h in &frame.hits {
                if h.id == 1 && h.hit.kind == HitType::Shock {
                    shock += h.hit.power;
                }
            }
            saw_blast |= frame
                .effects
                .iter()
                .any(|e| e.particles == "anomaly2\\electra2_blast");
            saw_light |= frame.blowout_light_started;
        }
        assert!(
            (shock - 1.0).abs() < 1e-4,
            "one blowout, one shock at full power for the actor at its middle"
        );
        assert!(
            saw_blast && saw_light && electra.state() == ZoneState::Accumulate,
            "the blast's particles and flash, then it gathers itself"
        );
        assert!(
            electra
                .blowout_light()
                .is_some_and(|(_, range)| range > 0.0 && range <= 30.0),
            "the flash fading"
        );
        let camera = [0.0f32, 0.9 + 1.5, 0.0];
        assert!(
            electra.effector_factor(&camera, 0.0) > 0.0,
            "the camera's effector near the mine"
        );
        assert!(
            electra.effector_factor(&far, 0.0) == 0.0,
            "and none far away"
        );
        // At the edge the power falls off.
        place(&mut actor, 1.9, 0.0);
        assert!(
            electra.power(1.9 - 0.9, electra.radius()) < 1.0
                && electra.power(3.0, electra.radius()) == 0.0,
            "power falls off to its radius"
        );
        // Out of it, it's left alone, and goes back to idle after the accumulation.
        place(&mut actor, 10.0, 0.0);
        nearby = vec![actor];
        electra.update(0.01, &nearby, &far, &mut frame);
        assert!(frame.left.len() == 1, "the actor leaves it");
        for _ in 0..16 {
            electra.update(0.1, &nearby, &far, &mut frame);
        }
        assert!(
            electra.state() == ZoneState::Idle,
            "nothing inside: idle again"
        );

        // A radiation field: a steady dose, about its power each second at its middle.
        let mut field = spawn.clone();
        field.shapes[0].sphere[3] = 15.0;
        let mut radiation = Zone::default();
        assert!(
            radiation.setup(
                &ini,
                "zone_field_radioactive",
                ZoneKind::Radioactive,
                &field,
                &origin,
                &no_angles
            ),
            "a radiation field is set up"
        );
        place(&mut actor, 0.0, 0.0);
        let mut crate_box = ZoneObject {
            id: 2,
            radius: 0.5,
            ..ZoneObject::default()
        };
        place(&mut crate_box, 1.0, 1.0);
        nearby = vec![actor, crate_box];
        let mut dose = 0.0f32;
        let mut box_hit = false;
        for _ in 0..300 {
            radiation.update(0.01, &nearby, &far, &mut frame);
            for h in &frame.hits {
                if h.id == 1 && h.hit.kind == HitType::Radiation {
                    dose += h.hit.power;
                }
                box_hit |= h.id == 2;
            }
        }
        assert!(
            dose > 0.045 && dose < 0.065,
            "about 0.02 a second for 3 s in a radiation field"
        );
        assert!(!box_hit, "a radiation field touches only the actor");

        // A gravitational mine: pulls the actor in, and the explosion hits it.
        let mut gravi = Zone::default();
        let mut gravi_spawn = spawn.clone();
        gravi_spawn.shapes[0].sphere[3] = 4.0;
        assert!(
            gravi.setup(
                &ini,
                "zone_mine_gravitational",
                ZoneKind::Mincer,
                &gravi_spawn,
                &origin,
                &no_angles
            ),
            "a gravitational mine is set up"
        );
        place(&mut actor, 3.0, 0.0);
        nearby = vec![actor];
        let mut pulled = false;
        let mut inward = false;
        for _ in 0..20 {
            gravi.update(0.01, &nearby, &far, &mut frame);
            for p in &frame.pulls {
                if p.id == 1 && p.velocity > 0.0 {
                    pulled = true;
                    inward = p.direction[0] < 0.0;
                }
            }
        }
        assert!(
            gravi.state() == ZoneState::Blowout && pulled && inward,
            "the gravitational mine pulls the actor toward its middle"
        );
        place(&mut actor, 0.5, 0.0);
        nearby = vec![actor];
        let mut strike = 0.0f32;
        for _ in 0..700 {
            gravi.update(0.01, &nearby, &far, &mut frame);
            for h in &frame.hits {
                if h.id == 1 && h.hit.kind == HitType::Strike {
                    strike += h.hit.power;
                }
            }
        }
        assert!(
            strike > 1.0,
            "the explosion strikes the actor near its middle"
        );

        // Burning fuzz: only something moving fast wakes it, and then it lashes out
        // (its attack cycle).
        let mut fuzz = Zone::default();
        let mut fuzz_spawn = spawn.clone();
        fuzz_spawn.startup_animation = "idle".to_string();
        fuzz_spawn.attack_animation = "attack".to_string();
        assert!(
            fuzz.setup(
                &ini,
                "zone_burning_fuzz",
                ZoneKind::Hairs,
                &fuzz_spawn,
                &origin,
                &no_angles
            ),
            "burning fuzz is set up"
        );
        place(&mut actor, 0.5, 0.0);
        actor.speed = 1.0;
        nearby = vec![actor];
        for _ in 0..10 {
            fuzz.update(0.01, &nearby, &far, &mut frame);
        }
        assert!(
            fuzz.state() == ZoneState::Idle,
            "burning fuzz sleeps while you creep"
        );
        actor.speed = 3.0;
        nearby = vec![actor];
        let mut animation = String::new();
        let mut burn = 0.0f32;
        for _ in 0..120 {
            fuzz.update(0.01, &nearby, &far, &mut frame);
            if !frame.animation.is_empty() {
                animation += &frame.animation;
                animation += ";";
            }
            for h in &frame.hits {
                burn += if h.hit.kind == HitType::ChemicalBurn {
                    h.hit.power
                } else {
                    0.0
                };
            }
        }
        assert_eq!(
            animation, "attack;idle;",
            "burning fuzz lashes out and settles"
        );
        assert!(burn > 0.0, "and burns");

        // A box-shaped zone: inside the box and not beyond its faces.
        let mut box_spawn = spawn.clone();
        box_spawn.shapes[0].kind = SpawnShapeType::Box;
        box_spawn.shapes[0].box_matrix =
            [4.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 1.0, 0.0];
        let mut box_zone = Zone::default();
        box_zone.setup(
            &ini,
            "zone_mine_electric",
            ZoneKind::MosquitoBald,
            &box_spawn,
            &origin,
            &no_angles,
        );
        let (inside, outside, side) = ([1.8f32, 1.0, 0.0], [3.0f32, 1.0, 0.0], [0.0f32, 1.0, 1.5]);
        assert!(
            box_zone.contact(&inside, 0.1)
                && !box_zone.contact(&outside, 0.5)
                && box_zone.contact(&side, 0.6)
                && !box_zone.contact(&side, 0.4),
            "a box shape's faces"
        );

        // A campfire: lit, put out (its light fading over three seconds) and lit again.
        let mut fire = Zone::default();
        assert!(
            fire.setup(
                &ini,
                "campfire",
                ZoneKind::Campfire,
                &spawn,
                &origin,
                &no_angles
            ),
            "a campfire is set up"
        );
        assert!(
            fire.is_on()
                && fire
                    .idle_light()
                    .is_some_and(|(_, height)| (height - 0.7).abs() < 1e-6),
            "a campfire burns with its light"
        );
        fire.turn_off(&mut frame);
        assert!(!fire.enabled() && frame.idle_changed, "put out");
        let nobody: Vec<ZoneObject> = Vec::new();
        fire.update(1.5, &nobody, &far, &mut frame);
        assert!(
            (fire.campfire_fade() - 0.5).abs() < 0.01 && fire.idle_light().is_some(),
            "its light fades out"
        );
        fire.update(2.0, &nobody, &far, &mut frame);
        assert!(
            fire.campfire_fade() == 0.0 && fire.idle_light().is_none(),
            "and is gone"
        );
        fire.turn_on(&mut frame);
        assert!(
            fire.enabled()
                && !frame.effects.is_empty()
                && frame.effects[0].particles == "explosions\\campfire_enabled",
            "lit again"
        );
        fire.set_enabled(false, &mut frame);
        assert!(!fire.enabled(), "a script disables it (disable_anomaly)");
        fire.set_enabled(true, &mut frame);
        assert!(
            fire.enabled() && fire.state() == ZoneState::Idle,
            "and enables it again (enable_anomaly)"
        );
        fire.set_max_power(0.25);
        assert!(
            (fire.max_power() - 0.25).abs() < 1e-6,
            "a script sets its power"
        );
        fire.set_position([1.0, 2.0, 3.0]);
        assert!(
            fire.position() == [1.0, 2.0, 3.0],
            "a moving zone (CTorridZone) follows its path"
        );
    }

    #[test]
    fn whole_numbers_as_the_games_platform_reads_them() {
        assert_eq!(strtoul("  42abc"), 42);
        assert_eq!(strtoul("+7"), 7);
        assert_eq!(strtoul("abc"), 0);
        assert_eq!(strtoul("-1"), 0xFFFF_FFFF);
        assert_eq!(strtoul("-3000000000"), 1_294_967_296);
        assert_eq!(strtoul("4294967295"), 0xFFFF_FFFF);
        assert_eq!(strtoul("99999999999"), 0xFFFF_FFFF);
    }

    #[test]
    fn the_cpps_two_pi_is_tau() {
        // `random_direction` uses `TAU` where the C++ writes 6.2831853f.
        let written: f32 = "6.2831853".parse().unwrap();
        assert_eq!(written.to_bits(), std::f32::consts::TAU.to_bits());
    }
}
