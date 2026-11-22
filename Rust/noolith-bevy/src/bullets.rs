//! The bullets the player's weapon fires, flown through the level. The
//! Unreal part of `UNoolithBulletSubsystem` (NoolithCombat.cpp, on the
//! `unreal-last` branch): Unreal traced each frame's stretch of a bullet's
//! flight on its visibility channel; here Avian's rays do, against the
//! level's collision, the props' boxes and what the physics moves. The
//! flight itself and what a hit does are the core's
//! (`noolith_game::bullets`).
//!
//! A bullet pushes a loose thing it hits, and its impact sounds as the
//! surface's game material has it. The impact's particles come with the
//! particles (stage 8), and bullets hitting people, monsters and the player
//! with them (stage 6).

use avian3d::prelude::{
    ColliderOf, Forces, RigidBody, SpatialQuery, SpatialQueryFilter, WriteRigidBodyForces,
};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use noolith_game::bullets::{Creature, Flights, Met, Tracer};

use crate::game::{Game, GameFrame, WeaponFrame};
use crate::models::AnimatedModel;
use crate::particles::PlayParticles;
use crate::people::{Flesh, Hurt};
use crate::sound::{LevelSurfaces, PlaySound};
use crate::{AppState, space};

/// The bullets in flight in the level.
#[derive(Resource, Default)]
struct Bullets(Flights);

pub struct BulletsPlugin;

impl Plugin for BulletsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Bullets>()
            .add_systems(
                Update,
                (fire, fly)
                    .chain()
                    .after(GameFrame)
                    .run_if(in_state(AppState::Playing)),
            )
            .add_systems(OnExit(AppState::Playing), |mut bullets: ResMut<Bullets>| {
                bullets.0.clear();
            });
    }
}

/// The frame's shots leave the barrel. The player has no body in the
/// physics for them to meet.
fn fire(game: Option<NonSend<Game>>, frame: Res<WeaponFrame>, mut bullets: ResMut<Bullets>) {
    let Some(game) = game else { return };
    if !frame.0.shots.is_empty() {
        bullets
            .0
            .fire(&frame.0.shots, game.player.ballistics(), None);
    }
}

/// Avian's rays as the bullets' tracer, with what each collider is of.
#[derive(SystemParam)]
struct Rays<'w, 's> {
    query: SpatialQuery<'w, 's>,
    colliders: Query<'w, 's, &'static ColliderOf>,
    kinds: Query<'w, 's, &'static RigidBody>,
    flesh: Query<'w, 's, &'static Flesh>,
    models: Query<'w, 's, &'static AnimatedModel>,
    places: Query<'w, 's, &'static GlobalTransform>,
}

impl Rays<'_, '_> {
    /// The body a collider is of.
    fn body(&self, collider: Entity) -> Entity {
        self.colliders.get(collider).map_or(collider, |of| of.body)
    }

    /// The bone of someone's model nearest a point (`BoneAt`), or "" for the
    /// whole body.
    fn bone_at(&self, body: Entity, point: Vec3) -> String {
        let Ok(model) = self.models.get(body) else {
            return String::new();
        };
        model
            .bones()
            .filter_map(|(name, joint)| {
                let at = self.places.get(joint).ok()?.translation();
                Some((name, at.distance_squared(point)))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or_else(String::new, |(name, _)| name.to_string())
    }
}

impl Tracer for Rays<'_, '_> {
    fn trace(&mut self, from: [f32; 3], to: [f32; 3], ignored: &[u64]) -> Option<Met> {
        let (from, to) = (space::xray_direction(from), space::xray_direction(to));
        let stretch = (to - from).length();
        let direction = Dir3::new(to - from).ok()?;
        let filter = SpatialQueryFilter::default().with_excluded_entities(
            ignored
                .iter()
                .filter_map(|&bits| Entity::try_from_bits(bits)),
        );
        let hit = self
            .query
            .cast_ray(from, direction, stretch, true, &filter)?;
        let body = self.body(hit.entity);
        let point = from + *direction * hit.distance;
        let creature = self.flesh.get(body).ok().map(|flesh| Creature {
            material: flesh.material,
            bone: self.bone_at(body, point),
        });
        Some(Met {
            point: space::xray_position(point),
            normal: space::xray_position(hit.normal),
            body: body.to_bits(),
            // The level's collision stands still; a prop's box does too, and
            // has no triangle of the level's near it.
            level: self.kinds.get(body) == Ok(&RigidBody::Static),
            creature,
        })
    }
}

/// A frame of the bullets' flight: what each meets is pushed, if the physics
/// moves it, and sounds as it is struck.
#[allow(clippy::too_many_arguments)]
fn fly(
    time: Res<Time>,
    mut bullets: ResMut<Bullets>,
    mut level: Option<ResMut<LevelSurfaces>>,
    mut rays: Rays,
    mut bodies: Query<Forces>,
    mut sounds: MessageWriter<PlaySound>,
    mut particles: MessageWriter<PlayParticles>,
    mut hurts: MessageWriter<Hurt>,
) {
    if bullets.0.is_empty() {
        return;
    }
    let surfaces = level.as_mut().map(|level| level.surfaces());
    let struck = bullets.0.step(time.delta_secs(), &mut rays, surfaces);
    for hit in struck {
        let point = space::xray_direction(hit.point);
        if hit.impulse > 0.0
            && let Some(body) = Entity::try_from_bits(hit.body)
            && rays.kinds.get(body) == Ok(&RigidBody::Dynamic)
            && let Ok(mut body) = bodies.get_mut(body)
        {
            let push = space::xray_direction(hit.direction) * hit.impulse;
            body.apply_linear_impulse_at_point(push, point);
        }
        if let Some(hurt) = hit.hit.clone()
            && let Some(body) = Entity::try_from_bits(hit.body)
            && let Ok(flesh) = rays.flesh.get(body)
        {
            debug!(
                "Noolith: a bullet hit {} on {:?}: {}",
                flesh.id, hurt.bone, hurt.power
            );
            hurts.write(Hurt {
                id: flesh.id,
                hit: hurt,
            });
        }
        if let Some(sound) = &hit.sound {
            sounds.write(PlaySound::at(sound, point));
        }
        if let Some(effect) = &hit.particles {
            let normal = space::xray_direction(hit.normal).normalize_or_zero();
            let where_at = if normal == Vec3::ZERO {
                Transform::from_translation(point)
            } else {
                let up = if normal.y.abs() > 0.999 {
                    Vec3::Z
                } else {
                    Vec3::Y
                };
                Transform::from_translation(point).looking_to(normal, up)
            };
            particles.write(PlayParticles::at(effect, where_at));
        }
        debug!(
            "Noolith: a bullet struck at {point}: {}, {}",
            hit.sound.as_deref().unwrap_or("no sound"),
            hit.particles.as_deref().unwrap_or("no particles")
        );
    }
}

/// Bullets flown through a small world of Avian's, without a window.
#[cfg(test)]
mod tests {
    use super::*;
    use avian3d::prelude::{Collider, LinearVelocity, PhysicsPlugins};
    use bevy::time::TimeUpdateStrategy;
    use noolith_data::game::weapon::Shot;
    use noolith_script::player::PlayerGame;
    use std::time::Duration;

    /// A world with a wall 20 m ahead along X-Ray's z (Bevy's -z) and a
    /// loose box of 10 kg 10 m ahead, a metre to the right.
    fn world() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, PhysicsPlugins::default()))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
                1.0 / 60.0,
            )))
            .insert_resource(avian3d::prelude::Gravity(Vec3::ZERO))
            .init_resource::<WeaponFrame>()
            .add_message::<PlaySound>()
            .add_message::<PlayParticles>()
            .add_message::<Hurt>()
            .init_resource::<Bullets>()
            .add_systems(Update, (fire, fly).chain());
        let wall = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::cuboid(10.0, 10.0, 1.0),
                Transform::from_xyz(0.0, 0.0, -20.5),
            ))
            .id();
        let crate_ = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(1.0, 1.0, 1.0),
                avian3d::prelude::Mass(10.0),
                Transform::from_xyz(1.0, 1.5, -10.5),
            ))
            .id();
        let game = PlayerGame::open(
            &std::env::temp_dir()
                .join("noolith-bevy-no-such-game")
                .to_string_lossy(),
        );
        app.world_mut().insert_non_send(Game { player: game });
        app.finish();
        app.cleanup();
        // The colliders come into the physics.
        for _ in 0..3 {
            app.update();
        }
        (app, wall, crate_)
    }

    /// Fires a shot along z from a place, and runs the frames it flies in.
    fn shoot(app: &mut App, x: f32) {
        app.world_mut().resource_mut::<WeaponFrame>().0.shots = vec![Shot {
            origin: [x, 1.5, 0.0],
            direction: [0.0, 0.0, 1.0],
            speed: 550.0,
            power: 0.4,
            impulse: 100.0,
            max_distance: 200.0,
            ..Shot::default()
        }];
        app.update();
        app.world_mut()
            .resource_mut::<WeaponFrame>()
            .0
            .shots
            .clear();
        for _ in 0..10 {
            app.update();
        }
    }

    #[test]
    fn a_bullet_stops_at_a_wall() {
        let (mut app, _, crate_) = world();
        shoot(&mut app, 0.0);
        assert!(
            app.world().resource::<Bullets>().0.is_empty(),
            "the wall stopped it"
        );
        let speed = app.world().get::<LinearVelocity>(crate_).expect("the box");
        assert!(speed.length() < 1e-4, "the box wasn't in its way");
    }

    #[test]
    fn a_bullet_pushes_what_the_physics_moves() {
        let (mut app, _, crate_) = world();
        shoot(&mut app, 1.0);
        let speed = app.world().get::<LinearVelocity>(crate_).expect("the box");
        // X-Ray's impulse of 100 is 2 kg m/s, less what the air took: a box
        // of 10 kg goes off at some 0.2 m/s, the way the bullet flew.
        assert!(
            (-0.25..=-0.05).contains(&speed.z) && speed.x.abs() < 0.05,
            "{speed:?}"
        );
    }

    /// The hits that reached people.
    #[derive(Resource, Default)]
    struct Taken(Vec<Hurt>);

    #[test]
    fn a_bullet_into_someone_goes_to_their_health() {
        let (mut app, _, _) = world();
        app.init_resource::<Taken>().add_systems(
            Update,
            (|mut hurts: MessageReader<Hurt>, mut taken: ResMut<Taken>| {
                taken.0.extend(hurts.read().cloned());
            })
            .after(fly),
        );
        // Someone 5 m ahead, a metre to the left.
        app.world_mut().spawn((
            RigidBody::Kinematic,
            Collider::capsule(0.3, 1.2),
            Transform::from_xyz(-1.0, 1.0, -5.0),
            Flesh {
                id: 42,
                material: noolith_game::health::HUMAN,
            },
        ));
        for _ in 0..3 {
            app.update();
        }
        shoot(&mut app, -1.0);
        let taken = &app.world().resource::<Taken>().0;
        assert_eq!(taken.len(), 1, "{taken:?}");
        assert_eq!(taken[0].id, 42);
        assert!(taken[0].hit.power > 0.0);
        assert!(taken[0].hit.bone.is_empty(), "no bones to be nearest");
    }
}
