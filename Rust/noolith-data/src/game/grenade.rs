//! Grenades. The port of `Converter/NoolithData/src/Game/Grenade.cpp` (OpenXRay
//! xrGame: `CMissile`, `CGrenade` and `CExplosive`).
//!
//! It has a grenade section's settings, the throw in the hand (the constant
//! force, or wound up while the key is held), the grenade's first velocity, and
//! what its blast and fragments do. The host flies the grenade, tests what
//! stands in the blast's way, and flies the fragments as bullets.

use crate::cpp::{clamp_f32, f32_to_i32, f32_to_u32, max_f32};
use crate::game::combat::{HitType, hit_type_from_name, random_float};
use crate::game::weapon::Shot;
use crate::ini::{Ini, get_item};
use crate::text::{atof, is_space, strtof};
use std::f32::consts::PI;

fn grenade_float(ini: &Ini, section: &str, line: &str, fallback: f32) -> f32 {
    ini.read_string(section, line)
        .map_or(fallback, |text| atof(text) as f32)
}

/// `exp_dist_extinction_factor`: at the blast radius, the wave is this many
/// times weaker.
const BLAST_EXTINCTION: f32 = 3.0;

/// C's `sscanf(text, "%f,%f,%f", ...)`: the numbers there are before the text
/// stops fitting (white space before a number, none before a comma). The rest
/// of `out` is left as it is.
fn scan_three(text: &str, out: &mut [f32; 3]) {
    let bytes = text.as_bytes();
    let mut pos = 0;
    for (i, value) in out.iter_mut().enumerate() {
        if i > 0 {
            if bytes.get(pos) != Some(&b',') {
                return;
            }
            pos += 1;
        }
        while pos < bytes.len() && is_space(bytes[pos] as char) {
            pos += 1;
        }
        let (number, used) = strtof(&text[pos..]);
        if used == 0 {
            return;
        }
        *value = number;
        pos += used;
    }
}

/// A grenade section's settings (`CMissile::Load`, `CExplosive::Load`).
#[derive(Clone, Debug, PartialEq)]
pub struct GrenadeParams {
    // The throw (metres a second).
    pub force_min: f32,
    pub force_const: f32,
    pub force_max: f32,
    pub force_grow_speed: f32,
    /// The fuse, from the throw.
    pub destroy_time_ms: u32,
    // The blast.
    pub blast: f32,
    pub blast_radius: f32,
    pub blast_impulse: f32,
    pub blast_type: HitType,
    pub up_throw_factor: f32,
    // The fragments.
    pub frags: i32,
    pub frags_radius: f32,
    pub frag_hit: f32,
    pub frag_impulse: f32,
    pub fragment_speed: f32,
    pub frag_type: HitType,
    // What the host shows and plays.
    pub explode_particles: String,
    pub explode_sound: String,
    pub light_color: [f32; 3],
    pub light_range: f32,
    pub light_time: f32,
    pub wallmark_size: f32,
    pub wallmark_section: String,
}

impl Default for GrenadeParams {
    fn default() -> Self {
        GrenadeParams {
            force_min: 10.0,
            force_const: 25.0,
            force_max: 30.0,
            force_grow_speed: 20.0,
            destroy_time_ms: 2500,
            blast: 0.0,
            blast_radius: 0.0,
            blast_impulse: 0.0,
            blast_type: HitType::Explosion,
            up_throw_factor: 0.0,
            frags: 0,
            frags_radius: 0.0,
            frag_hit: 0.0,
            frag_impulse: 0.0,
            fragment_speed: 0.0,
            frag_type: HitType::FireWound,
            explode_particles: String::new(),
            explode_sound: String::new(),
            light_color: [0.0; 3],
            light_range: 0.0,
            light_time: 0.0,
            wallmark_size: 0.0,
            wallmark_section: String::new(),
        }
    }
}

impl GrenadeParams {
    fn load_explosive(system: &Ini, section: &str, out: &mut GrenadeParams) {
        out.blast = grenade_float(system, section, "blast", 0.0);
        out.blast_radius = grenade_float(system, section, "blast_r", 0.0);
        out.blast_impulse = grenade_float(system, section, "blast_impulse", 0.0);
        out.frags = f32_to_i32(grenade_float(system, section, "frags", 0.0));
        out.frags_radius = grenade_float(system, section, "frags_r", 0.0);
        out.frag_hit = grenade_float(system, section, "frag_hit", 0.0);
        out.frag_impulse = grenade_float(system, section, "frag_hit_impulse", 0.0);
        out.fragment_speed = grenade_float(system, section, "fragment_speed", 0.0);
        if let Some(kind) = system.read_string(section, "hit_type_blast") {
            out.blast_type = hit_type_from_name(kind);
        }
        if let Some(kind) = system.read_string(section, "hit_type_frag") {
            out.frag_type = hit_type_from_name(kind);
        }
        out.up_throw_factor = grenade_float(system, section, "up_throw_factor", 0.0);
        out.wallmark_size = grenade_float(system, section, "wm_size", 0.0);
        if let Some(wm) = system.read_string(section, "wallmark_section") {
            out.wallmark_section = wm.trim().to_string();
        }
        if let Some(particles) = system.read_string(section, "explode_particles") {
            out.explode_particles = particles.to_string();
        }
        if let Some(sound) = system.read_string(section, "snd_explode") {
            out.explode_sound = get_item(sound, 0, ',');
        }
        if let Some(color) = system.read_string(section, "light_color") {
            scan_three(color, &mut out.light_color);
        }
        out.light_range = grenade_float(system, section, "light_range", 0.0);
        out.light_time = grenade_float(system, section, "light_time", 0.0);
    }

    /// Reads a hand grenade or bolt section. Returns `None` if the section has no
    /// throw settings.
    pub fn load(system: &Ini, section: &str) -> Option<GrenadeParams> {
        if !system.line_exist(section, "force_min") || !system.line_exist(section, "destroy_time") {
            return None;
        }
        let mut out = GrenadeParams {
            force_min: grenade_float(system, section, "force_min", 10.0),
            force_const: grenade_float(system, section, "force_const", 25.0),
            force_max: grenade_float(system, section, "force_max", 30.0),
            force_grow_speed: grenade_float(system, section, "force_grow_speed", 20.0),
            destroy_time_ms: f32_to_u32(max_f32(
                grenade_float(system, section, "destroy_time", 2500.0),
                0.0,
            )),
            ..GrenadeParams::default()
        };
        Self::load_explosive(system, section, &mut out);
        Some(out)
    }

    /// Reads a launched grenade or rocket section (`[wpn_fake_missile]`,
    /// `[wpn_fake_missile2]`, `[wpn_rpg7_missile]`).
    pub fn load_missile(system: &Ini, section: &str) -> Option<GrenadeParams> {
        if !system.section_exist(section)
            || (!system.line_exist(section, "blast") && !system.line_exist(section, "frags"))
        {
            return None;
        }
        let mut out = GrenadeParams {
            force_min: 0.0,
            force_const: 0.0,
            force_max: 0.0,
            force_grow_speed: 0.0,
            destroy_time_ms: f32_to_u32(max_f32(
                grenade_float(system, section, "force_explode_time", 10_000.0),
                50.0,
            )),
            ..GrenadeParams::default()
        };
        Self::load_explosive(system, section, &mut out);
        Some(out)
    }
}

/// The throw in the hand (`CMissile`'s states `eThrowStart`, `eReady` and
/// `eThrow`). The fire key throws at the constant force. The zoom key winds up
/// from the least force to the most while it's held, and throws when it's let
/// go.
#[derive(Clone, Debug)]
pub struct GrenadeThrow {
    params: GrenadeParams,
    force: f32,
    active: bool,
    constant: bool,
}

impl GrenadeThrow {
    pub fn new(params: &GrenadeParams) -> GrenadeThrow {
        GrenadeThrow {
            params: params.clone(),
            force: params.force_min,
            active: false,
            constant: false,
        }
    }

    /// kWPN_FIRE pressed (constant force) or kWPN_ZOOM pressed (winding up).
    /// Returns false if a throw is already under way.
    pub fn start(&mut self, constant_force: bool) -> bool {
        if self.active {
            return false;
        }
        self.active = true;
        self.constant = constant_force;
        self.force = self.params.force_min;
        true
    }

    /// A frame with the hand ready and the key still held: the force grows (the
    /// actor's only).
    pub fn hold(&mut self, dt: f32) {
        if !self.active || self.constant {
            return;
        }
        self.force = clamp_f32(
            self.force + self.params.force_grow_speed * dt,
            self.params.force_min,
            self.params.force_max,
        );
    }

    /// The key is let go, or the fire key's throw: returns the force the grenade
    /// leaves with, and the hand is free again.
    pub fn release(&mut self) -> f32 {
        let thrown = if self.constant {
            self.params.force_const
        } else {
            self.force
        };
        self.active = false;
        self.force = self.params.force_min;
        thrown
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// Returns how far the wind-up is, 0..1 (the HUD's throw bar).
    pub fn factor(&self) -> f32 {
        let span = self.params.force_max - self.params.force_min;
        if span > 0.0 {
            clamp_f32((self.force - self.params.force_min) / span, 0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// `CMissile::activate_physic_shell`: returns the grenade's first velocity,
/// with the thrower's own added.
pub fn grenade_velocity(
    direction: &[f32; 3],
    force: f32,
    thrower_velocity: Option<&[f32; 3]>,
) -> [f32; 3] {
    let length =
        (direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2])
            .sqrt();
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        out[i] = (if length > 1e-6 {
            direction[i] / length * force
        } else {
            0.0
        }) + thrower_velocity.map_or(0.0, |v| v[i]);
    }
    out
}

/// What the blast does to one thing (`CExplosive::ExplodeWaveProcessObject`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlastHit {
    pub power: f32,
    pub impulse: f32,
    /// From the explosion, thrown upwards by `up_throw_factor`.
    pub direction: [f32; 3],
    pub kind: HitType,
}

impl Default for BlastHit {
    fn default() -> Self {
        BlastHit {
            power: 0.0,
            impulse: 0.0,
            direction: [0.0, 1.0, 0.0],
            kind: HitType::Explosion,
        }
    }
}

impl BlastHit {
    pub fn any(&self) -> bool {
        self.impulse > 0.001 || self.power > 0.001
    }
}

/// The blast on a thing whose middle is at `target`, with the explosion at
/// `centre`. `cover` is the part of the blast that reaches it past what stands
/// between (1 for nothing in the way: the host's ray test, `CExplosive`'s shoot
/// factor). X-Ray averages five rays to random points of the thing's box, and
/// this takes its middle.
pub fn grenade_blast(
    params: &GrenadeParams,
    centre: &[f32; 3],
    target: &[f32; 3],
    cover: f32,
) -> BlastHit {
    let mut hit = BlastHit {
        kind: params.blast_type,
        ..BlastHit::default()
    };
    let mut dir = [
        target[0] - centre[0],
        target[1] - centre[1],
        target[2] - centre[2],
    ];
    let range = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
    // `CExplosive::TestPassEffect`: the wave's falloff with the distance, times
    // what gets past the cover.
    let radius_sq = params.blast_radius * params.blast_radius;
    let mut effect = 1.0f32;
    if range > 1e-4 {
        let denominator = range * range * (BLAST_EXTINCTION - 1.0) + radius_sq;
        effect = (if denominator > 0.0 {
            radius_sq / denominator
        } else {
            0.0
        }) * clamp_f32(cover, 0.0, 1.0);
        for d in &mut dir {
            *d /= range;
        }
    } else {
        dir = [0.0, 1.0, 0.0];
    }
    // `CExplosive` only tests the things its blast radius reaches.
    if range > params.blast_radius {
        effect = 0.0;
    }
    hit.power = params.blast * effect;
    hit.impulse = params.blast_impulse * effect;
    // `ExplodeWaveProcessObject`: the push is lifted by `up_throw_factor`, and made
    // a unit again.
    let lifted = (params.up_throw_factor * params.up_throw_factor
        + 1.0
        + 2.0 * params.up_throw_factor * dir[1])
        .sqrt();
    dir[1] += params.up_throw_factor;
    hit.direction = if lifted > 1e-6 {
        dir.map(|d| d / lifted)
    } else {
        [0.0, 1.0, 0.0]
    };
    hit
}

/// `CExplosive::Explode`'s fragments: `frags` bullets in random directions from
/// the explosion.
pub fn grenade_fragments(
    params: &GrenadeParams,
    centre: &[f32; 3],
    who: u32,
    grenade: u32,
) -> Vec<Shot> {
    let mut out = Vec::new();
    for _ in 0..params.frags {
        // `Fvector::random_dir`: even over the sphere.
        let z = random_float(-1.0, 1.0);
        let angle = random_float(0.0, 2.0 * PI);
        let r = max_f32(1.0 - z * z, 0.0).sqrt();
        out.push(Shot {
            origin: *centre,
            direction: [r * angle.cos(), r * angle.sin(), z],
            speed: params.fragment_speed,
            power: params.frag_hit,
            impulse: params.frag_impulse,
            max_distance: params.frags_radius,
            kind: params.frag_type,
            tracer: false,
            // The fragments' cartridge: every factor 1, and no tracer.
            armor_piercing: 1.0,
            pierce: 1.0,
            wallmark_size: params.wallmark_size,
            who,
            weapon: grenade,
            ..Shot::default()
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    /// The C++ `TestGrenade`.
    #[test]
    fn grenade() {
        let system = Ini::parse(
            "[grenade_f1]\nforce_min = 10\nforce_const = 25\nforce_max = 30\nforce_grow_speed = 20\ndestroy_time = 2500\nblast = 3\nblast_r = 5\n\
             blast_impulse = 150\nfrags = 12\nfrags_r = 20\nfrag_hit = 0.3\nfrag_hit_impulse = 50\nfragment_speed = 300\nhit_type_blast = explosion\n\
             hit_type_frag = fire_wound\nup_throw_factor = 1.2\nexplode_particles = explosions\\explosion_01\nlight_color = 1.9,1.4,0.5\n[medkit]\ncost = 1\n",
            "",
            &NoFiles,
        );
        let f1 = GrenadeParams::load(&system, "grenade_f1").expect("a grenade");
        assert!(
            GrenadeParams::load(&system, "medkit").is_none()
                && f1.destroy_time_ms == 2500
                && f1.frags == 12
                && f1.blast_type == HitType::Explosion
                && f1.frag_type == HitType::FireWound
                && (f1.light_color[1] - 1.4).abs() < 1e-5,
            "a section's throw, blast and fragments"
        );

        let mut hand = GrenadeThrow::new(&f1);
        assert!(
            hand.start(true) && !hand.start(false) && hand.active(),
            "one throw at a time"
        );
        hand.hold(1.0);
        assert!(
            hand.release() == 25.0 && !hand.active(),
            "the fire key throws at the constant force"
        );
        hand.start(false);
        hand.hold(0.5);
        assert!(
            (hand.factor() - 0.5).abs() < 1e-5,
            "the other key winds the throw up while it's held"
        );
        hand.hold(5.0);
        assert!(hand.release() == 30.0, "... up to the greatest force");
        let velocity = grenade_velocity(&[0.0, 0.0, 2.0], 25.0, Some(&[1.0, 0.0, 0.0]));
        assert!(
            velocity[0] == 1.0 && velocity[2] == 25.0,
            "leaves with its force along the throw and the thrower's own speed"
        );

        let (centre, near, far) = ([0.0f32; 3], [5.0f32, 0.0, 0.0], [6.0f32, 0.0, 0.0]);
        assert!(
            grenade_blast(&f1, &centre, &centre, 1.0).power == 3.0,
            "the whole blast at its middle"
        );
        let edge = grenade_blast(&f1, &centre, &near, 1.0);
        assert!(
            (edge.power - 1.0).abs() < 1e-5 && (edge.impulse - 50.0).abs() < 1e-4,
            "a third of it at the blast radius"
        );
        let lifted = (1.2f32 * 1.2 + 1.0).sqrt();
        assert!(
            (edge.direction[0] - 1.0 / lifted).abs() < 1e-5
                && (edge.direction[1] - 1.2 / lifted).abs() < 1e-5,
            "the push is thrown upwards"
        );
        assert!(
            (grenade_blast(&f1, &centre, &near, 0.5).power - 0.5).abs() < 1e-5
                && !grenade_blast(&f1, &centre, &far, 1.0).any(),
            "less behind cover, nothing past the radius"
        );
        let frags = grenade_fragments(&f1, &centre, 0, 7);
        assert_eq!(frags.len(), 12);
        for s in &frags {
            let d = &s.direction;
            assert!(
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - 1.0).abs() < 1e-4
                    && s.max_distance == 20.0
                    && s.power == 0.3
                    && s.kind == HitType::FireWound
                    && s.weapon == 7,
                "its fragments fly every way as bullets"
            );
        }
    }

    #[test]
    fn three_numbers_as_sscanf_reads_them() {
        let mut c = [9.0f32; 3];
        scan_three("1.5, 2,3", &mut c);
        assert_eq!(c, [1.5, 2.0, 3.0]);
        c = [9.0; 3];
        scan_three(" 1 ,2", &mut c);
        assert_eq!(c, [1.0, 9.0, 9.0]);
        c = [9.0; 3];
        scan_three("x", &mut c);
        assert_eq!(c, [9.0; 3]);

        let missile_ini = Ini::parse(
            "[wpn_fake_missile]\nblast = 3.0\nblast_r = 4.0\nblast_impulse = 100\nfrags = 10\nfrags_r = 10\nfrag_hit = 0.5\nfragment_speed = 100\nforce_explode_time = 10000\nwallmark_section = explosion_marks\n",
            "",
            &crate::ini::NoFiles,
        );
        let vog = GrenadeParams::load_missile(&missile_ini, "wpn_fake_missile").expect("missile");
        assert_eq!(
            (vog.blast, vog.blast_radius, vog.frags, vog.destroy_time_ms),
            (3.0, 4.0, 10, 10_000)
        );
        assert_eq!(vog.wallmark_section, "explosion_marks");
    }
}
