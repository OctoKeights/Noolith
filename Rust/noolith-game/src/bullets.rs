//! Bullets in flight through a level: the plain C++ of Unreal's
//! `UNoolithBulletSubsystem` (NoolithCombat.cpp, on the `unreal-last` branch).
//!
//! A bullet's path under gravity and the air, and what it does to a surface
//! it meets (stopped, off it, through it), are X-Ray's `CBulletManager`, in
//! `noolith_data::game::weapon::Bullet`. This module keeps the bullets fired,
//! gives each frame's stretch of each to the front end's physics to trace
//! (a [`Tracer`]), finds the game material of what was met, and says what the
//! front end is to do about it: push the thing, and play the impact of the
//! bullet's material on the surface's.
//!
//! Positions and directions are X-Ray's (metres, Y up).
//!
//! Something alive that a bullet meets is hit as its body's material has it,
//! on the bone nearest the hit, and the bullet goes through it once at most.
//!
//! Still to come, with the people of the levels shooting (stage 6 of
//! docs/BEVY_FRONT_END.md): bullets meeting the player, by the difficulty's
//! hit probability.

use noolith_data::game::combat::{Hit, random_int};
use noolith_data::game::weapon::{BallisticsConfig, Bullet, Shot};
use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};

use crate::surfaces::Surfaces;

type V3 = [f32; 3];

/// `noolith.BulletImpulseScale`: how hard bullets push loose objects, X-Ray's
/// hit impulse times this in kg cm/s.
pub const IMPULSE_SCALE: f32 = 2.0;
/// How near a hit has to be to a level triangle's plane to be on it (cm,
/// `FindMaterialAt`'s tolerance).
const SURFACE_TOLERANCE: f32 = 5.0;
/// How many things that don't stop bullets (bushes) one stretch is traced
/// past.
const PASSES: usize = 4;
/// How far past such a thing the trace goes on from (m).
const PAST: f32 = 0.02;
/// The bullets' own game material, whose pairs with the surfaces' have the
/// impacts' sounds and particles.
const BULLET_MATERIAL: &str = "objects\\bullet";

/// What a stretch of a bullet's flight met.
#[derive(Clone, Debug, PartialEq)]
pub struct Met {
    pub point: V3,
    /// The surface's normal there.
    pub normal: V3,
    /// What it is, as the front end knows it.
    pub body: u64,
    /// Whether it is the level's own collision, whose triangles have game
    /// materials. Anything else is an ordinary hard surface unless `material`
    /// names its `gamemtl.xr` entry.
    pub level: bool,
    /// Known `gamemtl.xr` material index on the collider or rigid body, if any.
    pub material: Option<usize>,
    /// Something alive, if it is one.
    pub creature: Option<Creature>,
}

/// Something alive that a bullet met.
#[derive(Clone, Debug, PartialEq)]
pub struct Creature {
    /// The game material its body is to a bullet
    /// (`crate::health::Health::body_material`).
    pub material: &'static str,
    /// The bone nearest the hit (lower case), or "" for the whole body.
    pub bone: String,
}

/// The front end's physics, as the bullets see it.
pub trait Tracer {
    /// The first thing the segment from `from` to `to` meets, leaving out
    /// the bodies `ignored`.
    fn trace(&mut self, from: V3, to: V3, ignored: &[u64]) -> Option<Met>;
}

/// A visible tracer streak for a bullet in flight this frame (X-Ray space, m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracerSegment {
    pub head: V3,
    pub tail: V3,
    pub width: f32,
    pub color: [f32; 3],
}

/// A static surface bullet/blast mark (`WallmarksEngine`, X-Ray space, m).
#[derive(Clone, Debug, PartialEq)]
pub struct Wallmark {
    pub texture: String,
    pub point: V3,
    pub normal: V3,
    pub size: f32,
}

/// A bullet met something: what the front end does about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Struck {
    pub body: u64,
    pub point: V3,
    pub normal: V3,
    /// The way the bullet flew.
    pub direction: V3,
    /// What to push the body by along `direction` at `point`, if the
    /// physics moves it (kg m/s); 0 for no push.
    pub impulse: f32,
    /// The impact's particles and sound, where the materials have them.
    pub particles: Option<String>,
    pub sound: Option<String>,
    pub wallmark: Option<Wallmark>,
    /// What it does to something alive: the hit its health takes.
    pub hit: Option<Hit>,
}

struct Flight {
    bullet: Bullet,
    /// What it doesn't meet: who fired it, plus penetrated bodies (up to `PASSES`).
    ignored: [u64; PASSES + 1],
    ignored_len: u8,
}

impl Flight {
    #[inline]
    fn ignored_slice(&self) -> &[u64] {
        &self.ignored[..usize::from(self.ignored_len)]
    }

    #[inline]
    fn push_ignored(&mut self, body: u64) {
        let idx = usize::from(self.ignored_len);
        if idx < self.ignored.len() {
            self.ignored[idx] = body;
            self.ignored_len += 1;
        }
    }
}

/// The bullets in flight.
#[derive(Default)]
pub struct Flights {
    flights: Vec<Flight>,
    tracers: Vec<TracerSegment>,
    /// The bullets' material in the library, once looked for.
    bullet_material: Option<Option<usize>>,
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(a: V3) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// X-Ray's position (m) in the converter's space (cm), which the level's
/// surfaces are in.
fn converted(xray: V3) -> V3 {
    [xray[2] * 100.0, xray[0] * 100.0, xray[1] * 100.0]
}

/// A random entry of a list (X-Ray picks impact sounds and particles at
/// random).
fn pick(list: &[String]) -> Option<String> {
    let count = i32::try_from(list.len()).ok().filter(|&count| count > 0)?;
    usize::try_from(random_int(count))
        .ok()
        .and_then(|index| list.get(index))
        .cloned()
}

/// The particles, sound and wallmark texture of a bullet on a surface: the
/// pair of the bullet's material and the surface's (`CBulletManager::StaticObjectHit`,
/// `DynamicObjectHit`).
fn impact(
    library: &GameMaterialLibrary,
    bullet: Option<usize>,
    surface: Option<usize>,
) -> (Option<String>, Option<String>, Option<String>) {
    let pair = bullet
        .zip(surface)
        .and_then(|(bullet, surface)| library.pair(bullet, surface));
    match pair {
        Some(pair) => (
            pick(&pair.collide_particles),
            pick(&pair.collide_sounds),
            pick(&pair.collide_marks),
        ),
        None => (None, None, None),
    }
}

impl Flights {
    /// Bullets leave the barrel (`Fire`). The shooter's own body isn't met.
    pub fn fire(&mut self, shots: &[Shot], config: &BallisticsConfig, shooter: Option<u64>) {
        let mut ignored = [0u64; PASSES + 1];
        let ignored_len = match shooter {
            Some(id) => {
                ignored[0] = id;
                1
            }
            None => 0,
        };
        for shot in shots {
            self.flights.push(Flight {
                bullet: Bullet::new(shot, config),
                ignored,
                ignored_len,
            });
        }
    }

    pub fn len(&self) -> usize {
        self.flights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.flights.is_empty()
    }

    /// Tracer segments active during the most recent [`Flights::step`].
    pub fn tracers(&self) -> &[TracerSegment] {
        &self.tracers
    }

    /// The level is left: its bullets with it.
    pub fn clear(&mut self) {
        self.flights.clear();
        self.tracers.clear();
        self.bullet_material = None;
    }

    /// A frame of every bullet's flight (`Tick`): each one's stretch is
    /// traced, and what it met is hit. Returns what was struck; the bullets
    /// that are done are gone.
    pub fn step(
        &mut self,
        dt: f32,
        tracer: &mut dyn Tracer,
        mut surfaces: Option<&mut Surfaces>,
    ) -> Vec<Struck> {
        let mut struck = Vec::new();
        self.tracers.clear();
        if dt <= 0.0 || self.flights.is_empty() {
            return struck;
        }
        let bullet_material = *self.bullet_material.get_or_insert_with(|| {
            surfaces
                .as_deref()
                .and_then(Surfaces::library)
                .and_then(|library| library.index_of(BULLET_MATERIAL))
        });
        let tracers_out = &mut self.tracers;
        self.flights.retain_mut(|flight| {
            fly(
                flight,
                dt,
                tracer,
                surfaces.as_deref_mut(),
                bullet_material,
                &mut struck,
                tracers_out,
            )
        });
        struck
    }
}

/// A stretch of one bullet's flight (`Step`); false when it's done. A
/// stretch meets one thing at most (a bullet through it or off it flies on
/// the next frame), but what doesn't stop bullets at all is traced past.
fn fly(
    flight: &mut Flight,
    dt: f32,
    tracer: &mut dyn Tracer,
    mut surfaces: Option<&mut Surfaces>,
    bullet_material: Option<usize>,
    struck: &mut Vec<Struck>,
    tracers_out: &mut Vec<TracerSegment>,
) -> bool {
    let (flying, from, to) = flight.bullet.advance(dt);
    let stretch = length(sub(to, from));
    if !flying && stretch < 1e-6 {
        return false;
    }
    if stretch < 1e-6 {
        return !flight.bullet.done();
    }
    let direction = sub(to, from).map(|d| d / stretch);
    let mut start = from;
    let mut reached = to;
    for _ in 0..PASSES {
        let Some(met) = tracer.trace(start, to, flight.ignored_slice()) else {
            break;
        };
        let surface = match &met.creature {
            // Something alive: its body's material.
            Some(creature) => surfaces
                .as_deref()
                .and_then(Surfaces::library)
                .and_then(|library| library.index_of(creature.material)),
            // The level's own collision: the triangle's game material, or a
            // static prop/pane collider's own material.
            None if met.level => surfaces
                .as_deref_mut()
                .and_then(|surfaces| {
                    surfaces.find_material_index_at(converted(met.point), SURFACE_TOLERANCE)
                })
                .or(met.material),
            None => met.material,
        };
        let material = surface.and_then(|index| surfaces.as_deref()?.material(index));
        let suppress_wm = material.is_some_and(|m| m.flags & GameMaterial::SUPPRESS_WALLMARKS != 0);
        let breakable_mtl = material.is_some_and(|m| m.flags & GameMaterial::BREAKABLE != 0);
        let hit = flight.bullet.hit_surface(&met.point, &met.normal, material);
        let (particles, sound, mark_tex) = match surfaces.as_deref().and_then(Surfaces::library) {
            Some(library) if !hit.passed || breakable_mtl => {
                impact(library, bullet_material, surface)
            }
            _ => (None, None, None),
        };
        let wm_size = flight.bullet.shot().wallmark_size;
        let wallmark = if met.level
            && met.creature.is_none()
            && !suppress_wm
            && !breakable_mtl
            && wm_size > 0.0
        {
            mark_tex.map(|texture| Wallmark {
                texture,
                point: met.point,
                normal: met.normal,
                size: wm_size,
            })
        } else {
            None
        };
        let struck_hit = match &met.creature {
            Some(creature) => {
                // Through a body once.
                flight.push_ignored(met.body);
                Some(flight.bullet.make_hit(&hit, &creature.bone))
            }
            None if !hit.passed || breakable_mtl => {
                if hit.passed {
                    flight.push_ignored(met.body);
                }
                Some(flight.bullet.make_hit(&hit, ""))
            }
            None => None,
        };
        struck.push(Struck {
            body: met.body,
            point: met.point,
            normal: met.normal,
            direction,
            // Loose things are pushed by the energy the bullet left in them.
            impulse: hit.impulse.max(0.0) * IMPULSE_SCALE * 0.01,
            particles,
            sound,
            wallmark,
            hit: struck_hit,
        });
        if !hit.passed {
            reached = met.point;
            break;
        }
        // Bushes: through without a stop; the rest of this stretch goes on
        // past them.
        start = [0, 1, 2].map(|i| met.point[i] + direction[i] * PAST);
    }
    let shot = *flight.bullet.shot();
    if shot.tracer {
        let dist = length(sub(reached, shot.origin));
        let gate = 1.4;
        if dist > gate + 0.2 {
            let cfg = flight.bullet.config();
            let seg_len = (flight.bullet.speed() * 0.033)
                .clamp(1.2, cfg.tracer_length_max.max(1.2))
                .min(dist - gate);
            let tail = [0, 1, 2].map(|i| reached[i] - direction[i] * seg_len);
            let c_idx = shot.tracer_color.clamp(0, 5) as usize;
            tracers_out.push(TracerSegment {
                head: reached,
                tail,
                width: cfg.tracer_width.max(0.04),
                color: cfg.tracer_colors[c_idx],
            });
        }
    }
    !flight.bullet.done()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wall across z at a distance, and the traces asked of it.
    struct Wall {
        z: f32,
        asked: Vec<Vec<u64>>,
    }

    impl Tracer for Wall {
        fn trace(&mut self, from: V3, to: V3, ignored: &[u64]) -> Option<Met> {
            self.asked.push(ignored.to_vec());
            if !(from[2] < self.z && to[2] >= self.z) {
                return None;
            }
            let t = (self.z - from[2]) / (to[2] - from[2]);
            Some(Met {
                point: [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t),
                normal: [0.0, 0.0, -1.0],
                body: 7,
                level: true,
                material: None,
                creature: None,
            })
        }
    }

    fn shot() -> Shot {
        Shot {
            origin: [0.0, 1.5, 0.0],
            direction: [0.0, 0.0, 1.0],
            speed: 550.0,
            power: 0.4,
            impulse: 100.0,
            max_distance: 200.0,
            ..Shot::default()
        }
    }

    #[test]
    fn a_bullet_strikes_what_is_in_its_way() {
        let mut flights = Flights::default();
        flights.fire(&[shot()], &BallisticsConfig::default(), Some(1));
        assert_eq!(flights.len(), 1);
        let mut wall = Wall {
            z: 55.0,
            asked: Vec::new(),
        };
        let mut struck = Vec::new();
        for _ in 0..30 {
            struck.extend(flights.step(1.0 / 60.0, &mut wall, None));
            if !struck.is_empty() {
                break;
            }
        }
        // 55 m at 550 m/s: a tenth of a second, some six frames.
        assert!((5..=8).contains(&wall.asked.len()), "{}", wall.asked.len());
        assert!(
            wall.asked.iter().all(|ignored| ignored == &[1]),
            "its shooter isn't met"
        );
        let hit = struck.first().expect("the wall is struck");
        assert_eq!(hit.body, 7);
        assert!((hit.point[2] - 55.0).abs() < 1e-3);
        assert!(hit.direction[2] > 0.99);
        // X-Ray's impulse of 100, less what the air took, in kg m/s.
        assert!(hit.impulse > 0.5 && hit.impulse <= 2.0, "{}", hit.impulse);
        // No game materials: nothing to play.
        assert!(hit.particles.is_none() && hit.sound.is_none());
    }

    /// Someone standing across z at a distance.
    struct Someone(Wall);

    impl Tracer for Someone {
        fn trace(&mut self, from: V3, to: V3, ignored: &[u64]) -> Option<Met> {
            let met = self.0.trace(from, to, ignored)?;
            Some(Met {
                level: false,
                creature: Some(Creature {
                    material: crate::health::HUMAN,
                    bone: "bip01_head".into(),
                }),
                ..met
            })
        }
    }

    #[test]
    fn a_bullet_hits_someone_on_the_bone_it_meets() {
        let mut flights = Flights::default();
        let mut fired = shot();
        fired.who = 0;
        flights.fire(&[fired], &BallisticsConfig::default(), None);
        let mut someone = Someone(Wall {
            z: 20.0,
            asked: Vec::new(),
        });
        let mut struck = Vec::new();
        for _ in 0..30 {
            struck.extend(flights.step(1.0 / 60.0, &mut someone, None));
        }
        let first = struck.first().expect("they were struck");
        let hit = first.hit.as_ref().expect("a hit for their health");
        assert_eq!(hit.bone, "bip01_head");
        assert_eq!(hit.who, 0, "the shooter's");
        assert!(hit.power > 0.0);
        assert!(
            someone
                .0
                .asked
                .iter()
                .skip_while(|ignored| ignored.is_empty())
                .all(|ignored| ignored == &[7]),
            "not met again"
        );
    }

    #[test]
    fn a_bullet_into_the_air_is_gone_in_the_end() {
        let mut flights = Flights::default();
        flights.fire(&[shot(), shot()], &BallisticsConfig::default(), None);
        let mut nothing = Wall {
            z: 1e9,
            asked: Vec::new(),
        };
        let mut frames = 0;
        while !flights.is_empty() && frames < 3000 {
            assert!(flights.step(1.0 / 60.0, &mut nothing, None).is_empty());
            frames += 1;
        }
        assert!(flights.is_empty(), "still flying after {frames} frames");
        // 200 m at 550 m/s and slowing: more than a third of a second.
        assert!(frames > 20, "{frames}");
    }

    #[test]
    fn tracer_shots_record_segments_even_on_first_frame_impact() {
        let mut flights = Flights::default();
        let mut s = shot();
        s.tracer = true;
        s.tracer_color = 2;
        flights.fire(&[s], &BallisticsConfig::default(), None);
        let mut wall = Wall {
            z: 6.0,
            asked: Vec::new(),
        };
        let struck = flights.step(1.0 / 30.0, &mut wall, None);
        assert_eq!(struck.len(), 1);
        assert!(flights.is_empty());
        assert_eq!(flights.tracers().len(), 1);
        let seg = flights.tracers()[0];
        assert!((seg.head[2] - 6.0).abs() < 1e-3);
        assert!(seg.tail[2] >= 1.4 - 1e-3 && seg.tail[2] < seg.head[2]);
    }
}
