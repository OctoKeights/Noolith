//! What a level's collision is made of, for the physics: its collision
//! cells' triangles without the walk-through ones, and which props get a box
//! to bump into. The port of `ANoolithLevelActor::AddCollision` and of the
//! prop boxes of `ANoolithLevelActor::AddProps` (NoolithLevelActor.cpp, on the
//! `unreal-last` branch), less the Unreal part (a hidden procedural mesh
//! cooked as complex collision): the front end gives these to its physics.
//!
//! All in the converter's space (cm, Z up), with X-Ray's clockwise
//! triangles, as the converter writes them.

use std::fs;
use std::path::Path;

use noolith_data::game_materials::{GameMaterial, GameMaterialLibrary};
use noolith_data::mesh::{Mesh, read_nmesh};

use crate::surfaces::{material_of_shader, remove_passable_triangles};

/// One collision cell's triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CollisionCell {
    /// cm.
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl CollisionCell {
    /// Builds a cell from a slice of triangle indices into `mesh.vertices`.
    fn from_indices(mesh: &Mesh, indices: &[u32], remap: &mut [u32]) -> CollisionCell {
        let mut cell = CollisionCell::default();
        remap.fill(u32::MAX);
        let (triangles, _) = indices.as_chunks::<3>();
        for triangle in triangles {
            if triangle.iter().any(|&i| i as usize >= mesh.vertices.len()) {
                continue;
            }
            cell.triangles.push(triangle.map(|i| {
                let local = &mut remap[i as usize];
                if *local == u32::MAX {
                    *local = cell.positions.len() as u32;
                    cell.positions.push(mesh.vertices[i as usize].position);
                }
                *local
            }));
        }
        cell
    }

    /// A collision cell's mesh, without the triangles of walk-through game
    /// materials (bushes, grass) if the game's materials are known, and with
    /// only the vertices left in use. Triangles naming a vertex the mesh
    /// doesn't have are left out.
    pub fn of_mesh(mut mesh: Mesh, library: Option<&GameMaterialLibrary>) -> CollisionCell {
        if let Some(library) = library {
            remove_passable_triangles(&mut mesh, library);
        }
        let mut remap = vec![u32::MAX; mesh.vertices.len()];
        CollisionCell::from_indices(&mesh, &mesh.indices, &mut remap)
    }

    /// Splits a collision cell's solid sections by their game material index in
    /// `library`, omitting walk-through (`PASSABLE`) sections.
    pub fn by_material(
        mesh: &Mesh,
        library: Option<&GameMaterialLibrary>,
    ) -> Vec<(Option<usize>, CollisionCell)> {
        let default_mtl = library.and_then(|lib| lib.index_of("default"));
        let mut by_mtl: Vec<(Option<usize>, Vec<u32>)> = Vec::new();
        if mesh.sections.is_empty() {
            by_mtl.push((default_mtl, mesh.indices.clone()));
        } else {
            for section in &mesh.sections {
                let mtl = mesh
                    .materials
                    .get(section.material_index as usize)
                    .and_then(|m| library.and_then(|lib| material_of_shader(&m.shader, lib)))
                    .or(default_mtl);
                let passable = mtl
                    .and_then(|idx| library?.materials().get(idx))
                    .is_some_and(|m| m.flags & GameMaterial::PASSABLE != 0);
                if passable {
                    continue;
                }
                let first = section.first_index as usize;
                let end = (first + section.index_count as usize).min(mesh.indices.len());
                let Some(slice) = mesh.indices.get(first..end) else {
                    continue;
                };
                if let Some((_, existing)) = by_mtl.iter_mut().find(|(k, _)| *k == mtl) {
                    existing.extend_from_slice(slice);
                } else {
                    by_mtl.push((mtl, slice.to_vec()));
                }
            }
        }
        let mut remap = vec![u32::MAX; mesh.vertices.len()];
        by_mtl
            .into_iter()
            .map(|(mtl, indices)| (mtl, CollisionCell::from_indices(mesh, &indices, &mut remap)))
            .filter(|(_, cell)| !cell.triangles.is_empty())
            .collect()
    }

    /// Reads a collision cell's `.nmesh` file split by game material.
    pub fn read_by_material(
        path: &Path,
        library: Option<&GameMaterialLibrary>,
    ) -> Result<Vec<(Option<usize>, CollisionCell)>, String> {
        let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mesh = read_nmesh(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(CollisionCell::by_material(&mesh, library))
    }

    /// A collision cell's `.nmesh` file.
    pub fn read(
        path: &Path,
        library: Option<&GameMaterialLibrary>,
    ) -> Result<CollisionCell, String> {
        let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mesh = read_nmesh(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(CollisionCell::of_mesh(mesh, library))
    }
}

/// Whether a prop of this model, with these bounds (cm, in its own space),
/// gets a box to bump into: anything bigger than a bottle (over 30 cm high
/// and 40 cm across), but not doors, which can't swing open yet and would
/// block the way.
pub fn prop_blocks(model: &str, min: [f32; 3], max: [f32; 3]) -> bool {
    let size = [0, 1, 2].map(|i| max[i] - min[i]);
    size[2] > 30.0 && size[0].max(size[1]) > 40.0 && !model.contains("/door")
}

/// The bounds of a mesh's vertices (cm), `None` for a mesh without any.
pub fn bounds(mesh: &Mesh) -> Option<([f32; 3], [f32; 3])> {
    let mut vertices = mesh.vertices.iter().map(|v| v.position);
    let first = vertices.next()?;
    Some(vertices.fold((first, first), |(min, max), p| {
        (
            [0, 1, 2].map(|i| min[i].min(p[i])),
            [0, 1, 2].map(|i| max[i].max(p[i])),
        )
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::{MeshMaterial, NmeshSection, NmeshVertex};

    fn mesh(indices: Vec<u32>) -> Mesh {
        let vertex = |x: f32, y: f32| NmeshVertex {
            position: [x, y, 0.0],
            ..NmeshVertex::default()
        };
        Mesh {
            vertices: vec![
                vertex(0.0, 0.0),
                vertex(1.0, 0.0),
                vertex(0.0, 1.0),
                vertex(1.0, 1.0),
            ],
            sections: vec![NmeshSection {
                first_index: 0,
                index_count: indices.len() as u32,
                material_index: 0,
            }],
            indices,
            materials: vec![MeshMaterial {
                shader: "gamemtl:0".into(),
                ..MeshMaterial::default()
            }],
            ..Mesh::default()
        }
    }

    #[test]
    fn cells_keep_the_vertices_they_use() {
        let cell = CollisionCell::of_mesh(mesh(vec![1, 2, 3, 0, 9, 1]), None);
        assert_eq!(cell.triangles, [[0, 1, 2]]);
        assert_eq!(
            cell.positions,
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]
        );
    }

    #[test]
    fn props_bigger_than_a_bottle_block() {
        assert!(prop_blocks("meshes/dynamics/box", [-40.0; 3], [40.0; 3]));
        assert!(!prop_blocks(
            "meshes/dynamics/bottle",
            [-5.0, -5.0, 0.0],
            [5.0, 5.0, 25.0]
        ));
        assert!(!prop_blocks(
            "meshes/dynamics/plank",
            [-50.0, -5.0, 0.0],
            [50.0, 5.0, 10.0]
        ));
        assert!(!prop_blocks(
            "meshes/dynamics/door/door_01",
            [-50.0; 3],
            [50.0; 3]
        ));
    }

    #[test]
    fn bounds_of_vertices() {
        assert_eq!(bounds(&mesh(vec![])), Some(([0.0; 3], [1.0, 1.0, 0.0])));
        assert_eq!(bounds(&Mesh::default()), None);
    }
}
