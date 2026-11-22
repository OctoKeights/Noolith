//! Headless tests for Bevy particle spawning, sprite batching, settings/distance
//! culling, target following, and one-shot vs static completion.

use std::path::PathBuf;
use std::time::Duration;

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::time::TimeUpdateStrategy;

use noolith_data::level_spawn::StaticParticle;
use noolith_data::particles::{
    PA_KILL_OLD, PA_MOVE, PA_SOURCE, PAction, PD_POINT, ParticleEffectDef,
};
use noolith_data::texture::{
    NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, write_ntex,
};

use super::gpu::{GpuParticleSim, GpuParticlesSupported};
use super::*;

fn push_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(b: &mut Vec<u8>, v: f32) {
    b.extend_from_slice(&v.to_le_bytes());
}

fn push_chunk(to: &mut Vec<u8>, id: u32, data: &[u8]) {
    push_u32(to, id);
    push_u32(to, data.len() as u32);
    to.extend_from_slice(data);
}

fn push_point(b: &mut Vec<u8>, p: [f32; 3]) {
    push_u32(b, PD_POINT);
    for v in p.into_iter().chain([0.0; 13]) {
        push_f32(b, v);
    }
}

fn encode_effect(
    name: &str,
    shader: &str,
    texture: &str,
    max: u32,
    flags: u32,
    time_limit: Option<f32>,
) -> Vec<u8> {
    let mut list = Vec::new();
    push_u32(&mut list, 3);
    for kind in [PA_SOURCE, PA_MOVE, PA_KILL_OLD] {
        push_u32(&mut list, kind);
        push_u32(&mut list, PAction::ALLOW_ROTATE);
        push_u32(&mut list, kind);
        match kind {
            PA_SOURCE => {
                push_point(&mut list, [0.0, 0.0, 0.0]);
                push_point(&mut list, [0.0, 1.0, 0.0]);
                push_point(&mut list, [0.0, 0.0, 0.0]);
                push_point(&mut list, [0.3, 0.3, 0.3]);
                push_point(&mut list, [1.0, 0.6, 0.2]);
                for v in [0.9, 120.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
                    push_f32(&mut list, v);
                }
            }
            PA_KILL_OLD => {
                push_f32(&mut list, 0.12);
                push_u32(&mut list, 0);
            }
            _ => {}
        }
    }
    let mut body = Vec::new();
    push_chunk(&mut body, 1, &1u16.to_le_bytes());
    push_chunk(&mut body, 2, format!("{name}\0").as_bytes());
    push_chunk(&mut body, 3, &max.to_le_bytes());
    push_chunk(&mut body, 4, &list);
    push_chunk(
        &mut body,
        5,
        &(ParticleEffectDef::SPRITE | flags).to_le_bytes(),
    );
    push_chunk(&mut body, 7, format!("{shader}\0{texture}\0").as_bytes());
    if let Some(limit) = time_limit {
        push_chunk(&mut body, 8, &limit.to_le_bytes());
    }
    body
}

fn write_test_game(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "noolith-bevy-particles-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    let pfx_dir = dir.join("textures").join("pfx");
    fs::create_dir_all(&pfx_dir).expect("create temp particle texture dir");

    let mut effects = Vec::new();
    push_chunk(
        &mut effects,
        0,
        &encode_effect(
            "pfx\\campfire",
            "particles\\alpha_add",
            "pfx\\ember",
            16,
            0,
            None,
        ),
    );
    push_chunk(
        &mut effects,
        1,
        &encode_effect(
            "pfx\\spark_hit",
            "particles\\blend",
            "pfx\\ember",
            8,
            ParticleEffectDef::TIME_LIMIT,
            Some(0.06),
        ),
    );
    let mut file = Vec::new();
    push_chunk(&mut file, 3, &effects);
    fs::write(dir.join("particles.xr"), &file).expect("write particles.xr");

    let image = TextureImage {
        format: PixelFormat::Rgba8,
        kind: TextureKind::Texture2D,
        width: 4,
        height: 4,
        depth: 1,
        faces: 1,
        has_alpha: true,
        source_format: "A8R8G8B8".to_owned(),
        mips: vec![NtexMip {
            width: 4,
            height: 4,
            depth: 1,
            reserved: 0,
            data_size: 64,
        }],
        data: vec![255; 64],
    };
    fs::write(
        pfx_dir.join("ember.ntex"),
        write_ntex(&image, TextureRole::Diffuse),
    )
    .expect("write ember.ntex");
    dir
}

fn test_app(game_dir: &Path) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            34,
        )))
        .init_resource::<Assets<Image>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ParticleMaterial>>()
        .insert_resource(Shell::new(None, game_dir.to_path_buf()))
        .init_resource::<ParticleCache>()
        .init_resource::<ParticleAssets>()
        .init_resource::<GpuParticlesSupported>()
        .init_resource::<GpuParticleSim>()
        .insert_resource(LevelChoice {
            game: "test_game".to_owned(),
            game_dir: game_dir.to_path_buf(),
            level: "test".to_owned(),
        })
        .add_message::<PlayParticles>()
        .add_message::<StopParticles>()
        .add_message::<ScriptParticleFinished>()
        .add_systems(
            PostUpdate,
            (
                spawn_level_particles,
                start_particles,
                stop_particles,
                follow_targets,
                tick_cpu_particles,
                tick_gpu_particles,
                reap_dropped_gpu_players,
                flush_gpu_particles,
            )
                .chain()
                .after(TransformSystems::Propagate),
        );
    app.finish();
    app.cleanup();
    // Prime Time so subsequent updates carry the 34 ms manual delta.
    app.update();
    app
}

#[test]
fn one_shot_spawns_sprites_and_despawns_while_static_stays_hidden() {
    let dir = write_test_game("oneshot");
    let mut app = test_app(&dir);

    let identity_unreal = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 100.0];
    app.insert_resource(LevelStaticParticles(vec![StaticParticle {
        effect: "pfx\\spark_hit".to_owned(),
        transform: identity_unreal,
    }]));
    app.world_mut().write_message(PlayParticles {
        effect: "pfx\\spark_hit".to_owned(),
        transform: Transform::from_xyz(1.0, 2.0, -3.0),
        keep: false,
        follow: None,
        entity: None,
        script_handle: Some(42),
    });

    app.update();

    let world = app.world_mut();
    assert_eq!(world.query::<&CpuParticleEffect>().iter(world).count(), 2);
    let sprite_count = world
        .query_filtered::<&Visibility, (
            With<Mesh3d>,
            With<MeshMaterial3d<ParticleMaterial>>,
            With<NotShadowCaster>,
            With<NoFrustumCulling>,
        )>()
        .iter(world)
        .filter(|v| **v != Visibility::Hidden)
        .count();
    assert_eq!(
        sprite_count, 2,
        "both effects draw sprite meshes on frame 1"
    );

    // Step past time_limit (60 ms) + kill_old (120 ms).
    let mut finished_handles = Vec::new();
    for _ in 0..12 {
        app.update();
        finished_handles.extend(
            app.world_mut()
                .resource_mut::<Messages<ScriptParticleFinished>>()
                .drain()
                .map(|m| m.0),
        );
    }

    assert_eq!(finished_handles, vec![42]);
    let world = app.world_mut();
    let remaining: Vec<&CpuParticleEffect> =
        world.query::<&CpuParticleEffect>().iter(world).collect();
    assert_eq!(remaining.len(), 1, "one-shot despawned; static kept");
    assert!(remaining[0].keep && remaining[0].finished);
    let visible_sprites = world
        .query_filtered::<&Visibility, With<MeshMaterial3d<ParticleMaterial>>>()
        .iter(world)
        .filter(|v| **v != Visibility::Hidden)
        .count();
    assert_eq!(
        visible_sprites, 0,
        "finished static effect hides its sprites"
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn settings_and_distance_pause_and_hide_particles() {
    let dir = write_test_game("culling");
    let mut app = test_app(&dir);

    app.world_mut()
        .spawn((Camera3d::default(), LevelPart, Transform::IDENTITY));
    app.world_mut().write_message(PlayParticles::at(
        "pfx\\campfire",
        Transform::from_xyz(0.0, 0.0, -50.0),
    ));
    app.update();

    let sprite_vis = |app: &mut App| -> Visibility {
        let world = app.world_mut();
        *world
            .query_filtered::<&Visibility, With<MeshMaterial3d<ParticleMaterial>>>()
            .single(world)
            .expect("one sprite section")
    };
    assert_eq!(sprite_vis(&mut app), Visibility::Inherited);

    // Pull `noolith.ParticleDistance` inside 50 m -> hides & pauses.
    app.world_mut()
        .resource_mut::<Shell>()
        .settings
        .set("noolith.ParticleDistance", 25.0);
    app.update();
    assert_eq!(sprite_vis(&mut app), Visibility::Hidden);

    // Restore distance, disable `noolith.Particles` -> stays hidden; re-enable -> visible.
    app.world_mut()
        .resource_mut::<Shell>()
        .settings
        .set("noolith.ParticleDistance", 150.0);
    app.world_mut()
        .resource_mut::<Shell>()
        .settings
        .set("noolith.Particles", 0.0);
    app.update();
    assert_eq!(sprite_vis(&mut app), Visibility::Hidden);

    app.world_mut()
        .resource_mut::<Shell>()
        .settings
        .set("noolith.Particles", 1.0);
    app.update();
    assert_eq!(sprite_vis(&mut app), Visibility::Inherited);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn follow_target_tracks_motion_and_stops_when_target_despawns() {
    let dir = write_test_game("follow");
    let mut app = test_app(&dir);

    let target = app
        .world_mut()
        .spawn(Transform::from_xyz(2.0, 1.0, -4.0))
        .id();
    let host = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(PlayParticles {
        effect: "pfx\\campfire".to_owned(),
        transform: Transform::IDENTITY,
        keep: false,
        follow: Some(target),
        entity: Some(host),
        script_handle: None,
    });
    app.update();

    app.world_mut()
        .get_mut::<Transform>(target)
        .expect("target")
        .translation = Vec3::new(6.0, 3.0, -8.0);
    app.update();
    assert_eq!(
        app.world()
            .get::<GlobalTransform>(host)
            .unwrap()
            .translation(),
        Vec3::new(6.0, 3.0, -8.0)
    );

    // Despawn followed target -> emitter stops deferred and despawns once particles expire.
    app.world_mut().entity_mut(target).despawn();
    for _ in 0..10 {
        app.update();
    }
    assert!(app.world().get_entity(host).is_err());

    // Non-deferred StopParticles despawns immediately.
    let immediate = app.world_mut().spawn_empty().id();
    app.world_mut().write_message(PlayParticles {
        effect: "pfx\\campfire".to_owned(),
        transform: Transform::IDENTITY,
        keep: false,
        follow: None,
        entity: Some(immediate),
        script_handle: None,
    });
    app.update();
    assert!(app.world().get_entity(immediate).is_ok());
    app.world_mut().write_message(StopParticles {
        entity: immediate,
        deferred: false,
    });
    app.update();
    assert!(app.world().get_entity(immediate).is_err());

    let _ = fs::remove_dir_all(dir);
}
