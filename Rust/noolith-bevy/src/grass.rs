//! The level's grass on screen: the port of how `UNoolithGrassComponent`
//! (NoolithGrass.cpp) drew the blocks `noolith_game::grass` places, and of
//! M_NoolithGrass (NoolithMaterialBuilder.cpp), on the `unreal-last` branch.
//!
//! Unreal kept a block's instances of each detail object in an instanced
//! mesh; here they're one mesh, built when the block is made. Grass is
//! alpha-tested and seen from both sides, lit as the ground it grows from:
//! its normal points up, on both sides, and it has no highlight (a highlight
//! along the blades turns whole fields white towards the sun). Swaying in the
//! wind isn't ported yet.

use std::collections::HashMap;
use std::time::Instant;

use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::Face;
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

/// The grass of the level on screen.
#[derive(Resource)]
pub struct LevelGrass {
    scene: GrassScene,
    images: Vec<Handle<Image>>,
    /// Each detail object's material, for the way the level is drawn now.
    materials: Vec<Option<Handle<StandardMaterial>>>,
    /// Each block's meshes.
    blocks: HashMap<BlockKey, Vec<Entity>>,
    /// The spacing the blocks were made at.
    density: f32,
}

impl LevelGrass {
    /// The grass, with the scene's images as handles, to be placed once
    /// `redraw` has given it its materials.
    pub fn new(scene: GrassScene, images: &[Handle<Image>]) -> LevelGrass {
        LevelGrass {
            scene,
            images: images.to_vec(),
            materials: Vec::new(),
            blocks: HashMap::new(),
            density: 0.0,
        }
    }

    /// Drops every block, to be made again.
    fn clear(&mut self, commands: &mut Commands) {
        for entity in self.blocks.drain().flat_map(|(_, entities)| entities) {
            commands.entity(entity).despawn();
        }
        self.scene.grass.clear();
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
        let images = &self.images;
        self.materials = self
            .scene
            .objects
            .iter()
            .map(|object| {
                let (_, image) = object.as_ref()?;
                let texture = image.and_then(|index| images.get(index)).cloned();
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

/// Drops the blocks the camera has left, makes the nearest ones it has come
/// to within a few milliseconds a frame, and gives shadows to those near it.
/// Grass turned off drops it all, and a new spacing makes it all again.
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
    let Some(camera) = cameras.iter().next() else {
        return;
    };
    if level.materials.is_empty() {
        return;
    }
    let eye = space::unreal_position(camera.translation());
    let changes = level.scene.grass.update(eye, settings);
    for key in &changes.dropped {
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

    let start = Instant::now();
    for key in changes.wanted {
        let LevelGrass {
            scene,
            materials,
            blocks,
            ..
        } = &mut *level;
        let per_object = scene
            .grass
            .build_block(key, settings.density, &mut scene.surfaces);
        let mut entities = Vec::new();
        for (index, instances) in per_object.iter().enumerate() {
            let (Some(Some((object, _))), Some(Some(material))) =
                (scene.objects.get(index), materials.get(index))
            else {
                continue;
            };
            let Some(mesh) = block_mesh(object, instances) else {
                continue;
            };
            entities.push(
                commands
                    .spawn((
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material.clone()),
                        Transform::IDENTITY,
                        NotShadowCaster,
                        DespawnOnExit(AppState::Playing),
                    ))
                    .id(),
            );
        }
        blocks.insert(key, entities);
        if start.elapsed().as_secs_f64() > grass::BUILD_BUDGET {
            break;
        }
    }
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
        assert!(block_mesh(&blade, &[]).is_none());
    }
}
