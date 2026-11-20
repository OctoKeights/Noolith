//! The level's grass on screen: the port of how `UNoolithGrassComponent`
//! (NoolithGrass.cpp) drew the blocks `noolith_game::grass` places, and of
//! M_NoolithGrass (NoolithMaterialBuilder.cpp), on the `unreal-last` branch.
//!
//! Unreal kept a block's instances of each detail object in an instanced
//! mesh; here they're one mesh, built when the block is made. Grass is
//! alpha-tested and seen from both sides, lit as the ground it grows from:
//! its normal points up, on both sides, and it has no highlight (a highlight
//! along the blades turns whole fields white towards the sun). Under Solari
//! the rays are traced against it too, alpha-tested, so it casts shadows.
//! Swaying in the wind isn't ported yet.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::Face;
use bevy::solari::prelude::RaytracingMesh3d;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use noolith_data::mesh::Mesh as Nmesh;
use noolith_game::grass::{self, BlockKey, Grass, GrassInstance, GrassSettings};
use noolith_game::surfaces::Surfaces;

use crate::shell::Shell;
use crate::{AppState, materials, space};

/// A level's grass as read: the placement, the surfaces it stands on, and
/// each detail object's mesh with the scene image of its texture.
pub struct GrassScene {
    pub grass: Grass,
    pub surfaces: Surfaces,
    /// `None` for an object that couldn't be made.
    pub objects: Vec<Option<(Nmesh, Option<usize>)>>,
}

/// What the blocks are made from, shared with the thread making them.
struct GrassWork {
    grass: Grass,
    surfaces: Surfaces,
    objects: Vec<Option<(Nmesh, Option<usize>)>>,
}

/// Blocks made on another thread: each block's meshes, by detail object.
type MadeBlocks = Vec<(BlockKey, Vec<(usize, Mesh)>)>;

/// The grass of the level on screen.
#[derive(Resource)]
pub struct LevelGrass {
    work: Arc<Mutex<GrassWork>>,
    /// The work has blocks it made that were dropped meanwhile, to forget
    /// (it was busy making more).
    forget: bool,
    images: Vec<Handle<Image>>,
    /// Each detail object's texture, as a scene image (`None` for an object
    /// that couldn't be made).
    textures: Vec<Option<Option<usize>>>,
    /// Each detail object's material, for the way the level is drawn now.
    materials: Vec<Option<Handle<StandardMaterial>>>,
    /// Each block's meshes.
    blocks: HashMap<BlockKey, Vec<Entity>>,
    /// The blocks being made, and the work making them.
    making: Option<(Task<MadeBlocks>, u32)>,
    /// The blocks being made that are still wanted: one dropped meanwhile
    /// is left out when it comes.
    pending: HashSet<BlockKey>,
    /// Counts the clears, so that blocks made before one are thrown away.
    generation: u32,
    /// The spacing the blocks were made at.
    density: f32,
    /// Drawn with Bevy's own lighting (else Solari's, which traces it).
    raster: bool,
}

impl LevelGrass {
    /// The grass, with the scene's images as handles, to be placed once
    /// `redraw` has given it its materials.
    pub fn new(scene: GrassScene, images: &[Handle<Image>]) -> LevelGrass {
        LevelGrass {
            textures: scene
                .objects
                .iter()
                .map(|object| object.as_ref().map(|(_, image)| *image))
                .collect(),
            work: Arc::new(Mutex::new(GrassWork {
                grass: scene.grass,
                surfaces: scene.surfaces,
                objects: scene.objects,
            })),
            forget: false,
            images: images.to_vec(),
            materials: Vec::new(),
            blocks: HashMap::new(),
            making: None,
            pending: HashSet::new(),
            generation: 0,
            density: 0.0,
            raster: true,
        }
    }

    /// Drops every block, to be made again.
    fn clear(&mut self, commands: &mut Commands) {
        for entity in self.blocks.drain().flat_map(|(_, entities)| entities) {
            commands.entity(entity).despawn();
        }
        // Forgotten when the work isn't busy.
        self.forget = true;
        self.pending.clear();
        self.generation += 1;
    }

    /// Makes the materials again for the way the level is drawn (deferred
    /// under Solari, forward under Bevy's own lighting), and the blocks with
    /// them.
    pub fn redraw(
        &mut self,
        commands: &mut Commands,
        assets: &mut Assets<StandardMaterial>,
        raster: bool,
    ) {
        self.clear(commands);
        self.raster = raster;
        let images = &self.images;
        self.materials = self
            .textures
            .iter()
            .map(|texture| {
                let texture = texture
                    .as_ref()?
                    .and_then(|index| images.get(index))
                    .cloned();
                Some(assets.add(StandardMaterial {
                    base_color_texture: texture,
                    alpha_mode: AlphaMode::Mask(0.5),
                    perceptual_roughness: 1.0,
                    reflectance: 0.0,
                    // Seen from both sides, and lit alike on both.
                    double_sided: false,
                    cull_mode: None::<Face>,
                    opaque_render_method: materials::render_method(raster),
                    ..default()
                }))
            })
            .collect();
    }
}

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            place_grass
                .run_if(in_state(AppState::Playing))
                .run_if(resource_exists::<LevelGrass>),
        )
        .add_systems(OnExit(AppState::Playing), |mut commands: Commands| {
            commands.remove_resource::<LevelGrass>();
        });
    }
}

/// The player's grass settings, and Unreal's console variables' defaults.
fn grass_settings(shell: &Shell) -> Option<GrassSettings> {
    shell
        .settings
        .is_on("noolith.Grass")
        .then(|| GrassSettings {
            distance: shell.settings.get("noolith.GrassDistance"),
            density: shell.settings.get("noolith.GrassDensity"),
            ..GrassSettings::default()
        })
}

/// Drops the blocks the camera has left, has the nearest ones it has come to
/// made on another thread (a few milliseconds' worth at a time), spawns them
/// when they're made, and gives shadows to those near the camera. Grass
/// turned off drops it all, and a new spacing makes it all again.
fn place_grass(
    mut commands: Commands,
    mut level: ResMut<LevelGrass>,
    shell: Res<Shell>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(settings) = grass_settings(&shell) else {
        if !level.blocks.is_empty() {
            level.clear(&mut commands);
        }
        return;
    };
    if settings.density != level.density {
        level.clear(&mut commands);
        level.density = settings.density;
    }
    if level.materials.is_empty() {
        return;
    }
    let level = &mut *level;

    // The blocks made since, unless they were made before a clear.
    if let Some((task, generation)) = level.making.as_mut()
        && let Some(made) = check_ready(task)
    {
        let stale = *generation != level.generation;
        level.making = None;
        // Made before a clear, perhaps after the work forgot its blocks: it
        // forgets them again.
        level.forget |= stale;
        for (key, block) in made {
            if stale || !level.pending.contains(&key) {
                continue;
            }
            let raster = level.raster;
            let entities = block
                .into_iter()
                .filter_map(|(object, mesh)| {
                    let material = level.materials.get(object)?.as_ref()?;
                    let mesh = meshes.add(mesh);
                    let mut entity = commands.spawn((
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::IDENTITY,
                        NotShadowCaster,
                        DespawnOnExit(AppState::Playing),
                    ));
                    if !raster {
                        entity.insert(RaytracingMesh3d(mesh));
                    }
                    Some(entity.id())
                })
                .collect();
            level.blocks.insert(key, entities);
        }
        // Those it had no time for are still missing, and wanted again.
        level.pending.clear();
    }

    let Some(camera) = cameras.iter().next() else {
        return;
    };
    let eye = space::unreal_position(camera.translation());
    // Busy making blocks: the camera's moves are seen to next frame.
    let Ok(mut work) = level.work.try_lock() else {
        return;
    };
    if level.forget {
        work.grass.clear();
        level.forget = false;
    }
    let changes = work.grass.update(eye, settings);
    drop(work);
    for key in &changes.dropped {
        level.pending.remove(key);
        for entity in level.blocks.remove(key).unwrap_or_default() {
            commands.entity(entity).despawn();
        }
    }
    for (key, shadows) in &changes.shadows {
        for &entity in level.blocks.get(key).into_iter().flatten() {
            if *shadows {
                commands.entity(entity).remove::<NotShadowCaster>();
            } else {
                commands.entity(entity).insert(NotShadowCaster);
            }
        }
    }

    // The next blocks wanted, nearest first, on another thread.
    let wanted = changes.wanted;
    if level.making.is_some() || wanted.is_empty() {
        return;
    }
    level.pending.extend(wanted.iter().copied());
    let work = Arc::clone(&level.work);
    let density = settings.density;
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let start = Instant::now();
        let mut made = Vec::new();
        let Ok(mut work) = work.lock() else {
            return made;
        };
        let GrassWork {
            grass,
            surfaces,
            objects,
        } = &mut *work;
        for key in wanted {
            let per_object = grass.build_block(key, density, surfaces);
            let block = per_object
                .iter()
                .enumerate()
                .filter_map(|(index, instances)| {
                    let (object, _) = objects.get(index)?.as_ref()?;
                    Some((index, block_mesh(object, instances)?))
                })
                .collect();
            made.push((key, block));
            if start.elapsed().as_secs_f64() > grass::BUILD_BUDGET {
                break;
            }
        }
        made
    });
    level.making = Some((task, level.generation));
}

/// A detail object's instances in a block as one mesh, in Bevy's space;
/// `None` if there are none.
fn block_mesh(object: &Nmesh, instances: &[GrassInstance]) -> Option<Mesh> {
    if instances.is_empty() || object.indices.is_empty() {
        return None;
    }
    let count = object.vertices.len() * instances.len();
    let mut positions = Vec::with_capacity(count);
    let mut uvs = Vec::with_capacity(count);
    let mut indices = Vec::with_capacity(object.indices.len() * instances.len());
    let (triangles, _) = object.indices.as_chunks::<3>();
    for instance in instances {
        let first = positions.len() as u32;
        for vertex in &object.vertices {
            positions.push(space::position(grass::place(instance, vertex.position)).to_array());
            uvs.push(vertex.uv0);
        }
        // The .nmesh's clockwise triangles, counter-clockwise for Bevy (see
        // space.rs).
        for &[a, b, c] in triangles {
            indices.extend([first + a, first + c, first + b]);
        }
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        // Solari traces only meshes with tangents; it has no bump map to
        // turn by them.
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_TANGENT,
            vec![[1.0f32, 0.0, 0.0, 1.0]; count],
        )
        .with_inserted_indices(Indices::U32(indices)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::NmeshVertex;

    #[test]
    fn a_blocks_instances_become_one_mesh() {
        let vertex = |x: f32, z: f32| NmeshVertex {
            position: [x, 0.0, z],
            uv0: [x, z],
            ..NmeshVertex::default()
        };
        let blade = Nmesh {
            vertices: vec![vertex(0.0, 0.0), vertex(10.0, 0.0), vertex(0.0, 40.0)],
            indices: vec![0, 1, 2],
            ..Nmesh::default()
        };
        let at = |x: f32| GrassInstance {
            object: 0,
            position: [x, 0.0, 0.0],
            yaw: 0.0,
            scale: 1.0,
            sun: 1.0,
            hemi: 1.0,
        };
        let mesh = block_mesh(&blade, &[at(0.0), at(100.0)]).unwrap();
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("not 32-bit indices");
        };
        assert_eq!(indices, &[0, 2, 1, 3, 5, 4]);
        let positions = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|positions| positions.as_float3())
            .unwrap();
        // The second blade 1 m further forward: Bevy's -Z.
        assert_eq!(positions[3], [0.0, 0.0, -1.0]);
        assert_eq!(positions[5], [0.0, 0.4, -1.0]);
        // With tangents, for Solari to trace it.
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        assert!(block_mesh(&blade, &[]).is_none());
    }
}
