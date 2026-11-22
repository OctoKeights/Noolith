//! Writes a small made-up converted game, `test_game`, with one level,
//! `test`, for checking the game's drawing where the games' own data can't
//! go: on the CI runners. Nothing in it comes from the games. Every texture is
//! drawn here, and every mesh is built here.
//!
//! `cargo run -p noolith-game --example make_test_level -- <folder>`, in
//! `Rust`, writes `<folder>/test_game`. Then
//! `noolith-bevy --data <folder> test_game test` loads it.
//!
//! The level is a square of terrain 40 m across, with a hill and a pond of
//! water, a brick box with X-Ray's bump maps, a pane of glass and a bush,
//! under the sun and a lamp: one of each of the level's base materials. Its
//! level.spawn has the player's start, three brick crates (a model of their
//! own, which the physics moves: the game's system.ltx makes them physic
//! objects) and a skinned post, whose idle motion bends it at its middle. The
//! game's configs give the player a gun (slot 3) with made-up hands to hold
//! it: a sleeve with the gun at its end, turned a little to the left so the
//! gun's side shows, and without the silencer its model has. A box of its
//! ammunition lies in front of the player, to be picked up. It is
//! in the converter's space, as the converter writes levels: centimetres, X
//! forward, Y right, Z up, and triangles clockwise seen from their front. The
//! terrain's shader is in a shaders.xr of its own, holding only X-Ray's
//! terrain blender; the grass grows on the flat ground, placed on the
//! terrain's collision (of earth, in a gamemtl.xr of one material). The game
//! has one weather, default_clear, in Call of Pripyat's form, with its own
//! sky cube maps and clouds, and starts at three in the afternoon.

use std::fs;
use std::path::Path;

use noolith_data::animation::{AnimationMotion, AnimationSet, AnimationTrack, write_nanim};
use noolith_data::mesh::{
    BlendMode, Mesh, MeshBone, MeshMaterial, NmeshSection, NmeshSkin, NmeshVertex,
    compute_tangents, write_nmesh,
};
use noolith_data::particles::{
    PA_KILL_OLD, PA_MOVE, PA_SOURCE, PAction, PD_BOX, PD_POINT, ParticleEffectDef,
    ParticleGroupItem,
};
use noolith_data::texture::{
    NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, is_srgb_role, write_ntex,
};

/// An RGBA image of a side, with its mips halved by averaging.
fn texture(side: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> TextureImage {
    let mut level: Vec<[u8; 4]> = (0..side * side)
        .map(|i| pixel(i % side, i / side))
        .collect();
    let mut image = TextureImage {
        format: PixelFormat::Rgba8,
        kind: TextureKind::Texture2D,
        width: side,
        height: side,
        depth: 1,
        faces: 1,
        has_alpha: true,
        source_format: "A8R8G8B8".to_owned(),
        ..TextureImage::default()
    };
    let mut size = side;
    loop {
        image.mips.push(NtexMip {
            width: size,
            height: size,
            depth: 1,
            reserved: 0,
            data_size: u64::from(size * size * 4),
        });
        image.data.extend(level.iter().flatten());
        if size == 1 {
            break;
        }
        let half = size / 2;
        level = (0..half * half)
            .map(|i| {
                let (x, y) = (i % half * 2, i / half * 2);
                let at = |dx: u32, dy: u32| level[((y + dy) * size + x + dx) as usize];
                let mut out = [0u8; 4];
                for (c, value) in out.iter_mut().enumerate() {
                    let sum: u32 = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)]
                        .iter()
                        .map(|p| u32::from(p[c]))
                        .sum();
                    *value = (sum / 4) as u8;
                }
                out
            })
            .collect();
        size = half;
    }
    image
}

/// A cube map of a side, coloured by the direction each texel looks along
/// (X-Ray's, as the game samples its cube maps), with its mips: each mip's
/// six faces one after another, as a converted cube map has them.
fn cube(side: u32, colour: impl Fn([f32; 3]) -> [u8; 4]) -> TextureImage {
    let faces: Vec<TextureImage> = (0..6)
        .map(|face| {
            texture(side, |x, y| {
                let c = |t: u32| 2.0 * (t as f32 + 0.5) / side as f32 - 1.0;
                let (u, v) = (c(x), c(y));
                // +X, -X, +Y, -Y, +Z, -Z, as Direct3D and Vulkan lay them out.
                let d = match face {
                    0 => [1.0, -v, -u],
                    1 => [-1.0, -v, u],
                    2 => [u, 1.0, v],
                    3 => [u, -1.0, -v],
                    4 => [u, -v, 1.0],
                    _ => [-u, -v, -1.0],
                };
                let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                colour(d.map(|axis| axis / length))
            })
        })
        .collect();
    let mut image = TextureImage {
        kind: TextureKind::Cube,
        faces: 6,
        has_alpha: false,
        ..faces[0].clone()
    };
    image.data.clear();
    let mut offset = 0;
    for mip in &mut image.mips {
        let bytes = mip.data_size as usize;
        for face in &faces {
            image.data.extend(&face.data[offset..offset + bytes]);
        }
        mip.data_size *= 6;
        offset += bytes;
    }
    image
}

/// A sky: from the horizon's colour to the zenith's, and the ground's
/// below.
fn sky(horizon: [f32; 3], zenith: [f32; 3], ground: [f32; 3]) -> impl Fn([f32; 3]) -> [u8; 4] {
    move |d: [f32; 3]| {
        let up = d[1];
        let colour: Vec<u8> = (0..3)
            .map(|c| {
                let value = if up >= 0.0 {
                    let t = up.sqrt();
                    horizon[c] + (zenith[c] - horizon[c]) * t
                } else {
                    let t = (-up * 4.0).min(1.0);
                    horizon[c] + (ground[c] - horizon[c]) * t
                };
                value as u8
            })
            .collect();
        [colour[0], colour[1], colour[2], 255]
    }
}

/// One hour of the test weather, in Call of Pripyat's form.
fn hour(time: &str, sky: &str, sun: [f32; 3], hemi: f32, sky_colour: f32, cover: f32) -> String {
    let [r, g, b] = sun;
    format!(
        "[{time}]\n\
         ambient = \n\
         ambient_color = 0.02, 0.02, 0.02\n\
         clouds_color = 1.0, 1.0, 1.0, {cover}, 1.6\n\
         clouds_texture = sky\\test_clouds\n\
         far_plane = 400\n\
         fog_color = {f:.3}, {f:.3}, {g2:.3}\n\
         fog_density = 0.4\n\
         fog_distance = 300\n\
         hemisphere_color = {hemi}, {hemi}, {h2:.3}, 1.0\n\
         sky_color = {sky_colour}, {sky_colour}, {sky_colour}\n\
         sky_rotation = 0\n\
         sky_texture = sky\\{sky}\n\
         sun_color = {r}, {g}, {b}\n\n",
        f = sky_colour * 0.75,
        g2 = sky_colour * 0.8,
        h2 = hemi * 1.1,
    )
}

/// A cheap repeatable noise in 0..1.
fn noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The noise in cells of a size, blended smoothly between their corners and
/// repeating every `period` cells.
fn smooth_noise(x: u32, y: u32, cell: u32, period: u32) -> f32 {
    let (cx, cy) = (x / cell, y / cell);
    let ease = |t: u32| {
        let t = (t % cell) as f32 / cell as f32;
        t * t * (3.0 - 2.0 * t)
    };
    let (tx, ty) = (ease(x), ease(y));
    let at = |dx: u32, dy: u32| noise((cx + dx) % period, (cy + dy) % period);
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    top + (bottom - top) * ty
}

fn vertex(position: [f32; 3], normal: [f32; 3], uv: [f32; 2]) -> NmeshVertex {
    NmeshVertex {
        position,
        normal,
        uv0: uv,
        uv1: uv,
        color: [255, 255, 255, 255],
        ..NmeshVertex::default()
    }
}

/// A quad of four corners in order round it, facing the way of `normal`:
/// two triangles clockwise seen from their front, as the converter writes
/// them, whose front is where (b - a) x (d - a) points. Corners going round
/// the other way are taken the other way round.
fn quad(mesh: &mut Mesh, corners: [[f32; 3]; 4], normal: [f32; 3], repeat: f32) {
    let [a, b, c, d] = corners;
    let edge = |to: [f32; 3]| [to[0] - a[0], to[1] - a[1], to[2] - a[2]];
    let (u, v) = (edge(b), edge(d));
    let front = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let facing: f32 = front.iter().zip(normal).map(|(f, n)| f * n).sum();
    let corners = if facing < 0.0 { [a, d, c, b] } else { corners };
    let first = mesh.vertices.len() as u32;
    let uvs = [[0.0, repeat], [repeat, repeat], [repeat, 0.0], [0.0, 0.0]];
    for (corner, uv) in corners.into_iter().zip(uvs) {
        mesh.vertices.push(vertex(corner, normal, uv));
    }
    mesh.indices
        .extend([first, first + 1, first + 3, first + 1, first + 2, first + 3]);
}

fn section(mesh: &mut Mesh, first_index: u32, material: u32) {
    let index_count = mesh.indices.len() as u32 - first_index;
    mesh.sections.push(NmeshSection {
        first_index,
        index_count,
        material_index: material,
    });
}

fn material(shader: &str, textures: &str, blend: BlendMode) -> MeshMaterial {
    MeshMaterial {
        shader: shader.to_owned(),
        textures: textures.to_owned(),
        blend,
        flags: 0,
    }
}

/// Half the side of the level (cm).
const HALF: f32 = 2000.0;
/// The terrain's squares along a side.
const SQUARES: u32 = 64;
/// The pond: its middle, radius and depth (cm), and its water's height.
const POND: ([f32; 2], f32, f32, f32) = ([-1000.0, 1000.0], 500.0, 200.0, -40.0);

/// The terrain's height (cm): flat, with a steep hill and the pond's hollow.
fn height(x: f32, y: f32) -> f32 {
    let bump = |centre: [f32; 2], radius: f32| {
        let (dx, dy) = (x - centre[0], y - centre[1]);
        (-(dx * dx + dy * dy) / (radius * radius)).exp()
    };
    let (pond, radius, depth, _) = POND;
    900.0 * bump([-1200.0, -1200.0], 550.0) - depth * bump(pond, radius)
}

/// The terrain: a grid of squares with its colour map laid straight down
/// over the whole level.
fn terrain(mesh: &mut Mesh) {
    let step = 2.0 * HALF / SQUARES as f32;
    let first = mesh.vertices.len() as u32;
    for j in 0..=SQUARES {
        for i in 0..=SQUARES {
            let (x, y) = (-HALF + i as f32 * step, -HALF + j as f32 * step);
            let e = 1.0;
            let dx = (height(x + e, y) - height(x - e, y)) / (2.0 * e);
            let dy = (height(x, y + e) - height(x, y - e)) / (2.0 * e);
            let length = (dx * dx + dy * dy + 1.0).sqrt();
            mesh.vertices.push(vertex(
                [x, y, height(x, y)],
                [-dx / length, -dy / length, 1.0 / length],
                [i as f32 / SQUARES as f32, 1.0 - j as f32 / SQUARES as f32],
            ));
        }
    }
    let at = |i: u32, j: u32| first + j * (SQUARES + 1) + i;
    for j in 0..SQUARES {
        for i in 0..SQUARES {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            mesh.indices.extend([a, b, d, b, c, d]);
        }
    }
}

/// A box of 2 m on the flat ground, 8 m ahead.
fn brick_box(mesh: &mut Mesh) {
    let up = [0.0, 0.0, 1.0];
    let (x0, x1, y0, y1, z1) = (700.0, 900.0, -100.0, 100.0, 200.0);
    let faces = [
        // Top, front (facing -X), back, left (-Y), right (+Y).
        ([[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]], up),
        (
            [[x0, y1, 0.0], [x0, y1, z1], [x0, y0, z1], [x0, y0, 0.0]],
            [-1.0, 0.0, 0.0],
        ),
        (
            [[x1, y0, 0.0], [x1, y0, z1], [x1, y1, z1], [x1, y1, 0.0]],
            [1.0, 0.0, 0.0],
        ),
        (
            [[x0, y0, 0.0], [x0, y0, z1], [x1, y0, z1], [x1, y0, 0.0]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x1, y1, 0.0], [x1, y1, z1], [x0, y1, z1], [x0, y1, 0.0]],
            [0.0, 1.0, 0.0],
        ),
    ];
    for (corners, normal) in faces {
        quad(mesh, corners, normal, 1.0);
    }
}

/// A bush of two crossed cards, each with a mirrored copy, as X-Ray's
/// two-sided leaves are.
fn bush(mesh: &mut Mesh) {
    let (x, y, half, top) = (300.0, 600.0, 90.0, 160.0);
    for (dx, dy) in [(half, 0.0), (0.0, half)] {
        let corners = [
            [x - dx, y - dy, 0.0],
            [x + dx, y + dy, 0.0],
            [x + dx, y + dy, top],
            [x - dx, y - dy, top],
        ];
        let normal = [dy / half, -dx / half, 0.0];
        quad(mesh, corners, normal, 1.0);
        let [a, b, c, d] = corners;
        quad(mesh, [b, a, d, c], normal.map(|n| -n), 1.0);
    }
}

/// The cell: the terrain, the box, the bush, a pane of glass and the pond's
/// water, a section each.
fn cell() -> Mesh {
    let mut mesh = Mesh::default();
    let mut first = 0;
    let mut next = |mesh: &mut Mesh, material: u32| {
        section(mesh, first, material);
        first = mesh.indices.len() as u32;
    };
    terrain(&mut mesh);
    next(&mut mesh, 0);
    brick_box(&mut mesh);
    next(&mut mesh, 1);
    bush(&mut mesh);
    next(&mut mesh, 2);
    // Glass, 2 m wide, beside the box, facing the way back.
    quad(
        &mut mesh,
        [
            [500.0, 400.0, 0.0],
            [500.0, 200.0, 0.0],
            [500.0, 200.0, 150.0],
            [500.0, 400.0, 150.0],
        ],
        [-1.0, 0.0, 0.0],
        1.0,
    );
    next(&mut mesh, 3);
    let ([px, py], radius, _, level) = POND;
    let r = radius * 1.4;
    quad(
        &mut mesh,
        [
            [px - r, py - r, level],
            [px + r, py - r, level],
            [px + r, py + r, level],
            [px - r, py + r, level],
        ],
        [0.0, 0.0, 1.0],
        4.0,
    );
    next(&mut mesh, 4);

    mesh.materials = vec![
        material(
            "terrain\\test_terrain",
            "levels/test/terrain/test_terrain",
            BlendMode::Opaque,
        ),
        material("default", "textures/test/bricks", BlendMode::Opaque),
        material(
            "flora\\leaf_wave",
            "textures/test/leaves",
            BlendMode::Masked,
        ),
        material("default", "textures/test/glass", BlendMode::Translucent),
        material(
            "effects\\water",
            "textures/water/test_water",
            BlendMode::Translucent,
        ),
    ];
    compute_tangents(&mut mesh);
    mesh
}

/// A brick crate of 80 cm, standing on its middle, a model of its own
/// (`meshes/dynamics/test/test_crate`) for the level's props.
fn crate_model() -> Mesh {
    box_model(40.0, 80.0, "textures/test/bricks")
}

/// A box of ammunition, 30 cm across and 45 high (to show over the grass),
/// of metal
/// (`meshes/dynamics/test/test_ammo_box`): an item lying in the level.
fn ammo_box_model() -> Mesh {
    box_model(15.0, 45.0, "textures/test/metal")
}

/// A box standing on the middle of its base: half its side, its height (cm)
/// and its texture.
fn box_model(h: f32, top: f32, texture: &str) -> Mesh {
    let mut mesh = Mesh::default();
    let faces = [
        (
            [[-h, -h, top], [h, -h, top], [h, h, top], [-h, h, top]],
            [0.0, 0.0, 1.0],
        ),
        (
            [[-h, h, 0.0], [-h, h, top], [-h, -h, top], [-h, -h, 0.0]],
            [-1.0, 0.0, 0.0],
        ),
        (
            [[h, -h, 0.0], [h, -h, top], [h, h, top], [h, h, 0.0]],
            [1.0, 0.0, 0.0],
        ),
        (
            [[-h, -h, 0.0], [-h, -h, top], [h, -h, top], [h, -h, 0.0]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[h, h, 0.0], [h, h, top], [-h, h, top], [-h, h, 0.0]],
            [0.0, 1.0, 0.0],
        ),
    ];
    for (corners, normal) in faces {
        quad(&mut mesh, corners, normal, 0.4);
    }
    section(&mut mesh, 0, 0);
    mesh.materials = vec![material("default", texture, BlendMode::Opaque)];
    compute_tangents(&mut mesh);
    mesh
}

/// A brick post of 2 m, a skinned model with a motion of its own
/// (`meshes/dynamics/test/test_post`): its lower half is on its root bone,
/// its upper half on a bone 1 m up.
fn post_model() -> Mesh {
    let mut mesh = Mesh::default();
    let h = 15.0;
    for (bone, (z0, z1)) in [(0.0, 100.0), (100.0, 200.0)].into_iter().enumerate() {
        let first = mesh.vertices.len();
        let faces = [
            (
                [[-h, -h, z1], [h, -h, z1], [h, h, z1], [-h, h, z1]],
                [0.0, 0.0, 1.0],
            ),
            (
                [[-h, h, z0], [-h, h, z1], [-h, -h, z1], [-h, -h, z0]],
                [-1.0, 0.0, 0.0],
            ),
            (
                [[h, -h, z0], [h, -h, z1], [h, h, z1], [h, h, z0]],
                [1.0, 0.0, 0.0],
            ),
            (
                [[-h, -h, z0], [-h, -h, z1], [h, -h, z1], [h, -h, z0]],
                [0.0, -1.0, 0.0],
            ),
            (
                [[h, h, z0], [h, h, z1], [-h, h, z1], [-h, h, z0]],
                [0.0, 1.0, 0.0],
            ),
        ];
        for (corners, normal) in faces {
            quad(&mut mesh, corners, normal, 0.3);
        }
        mesh.skin
            .extend((first..mesh.vertices.len()).map(|_| NmeshSkin {
                bones: [bone as u16, 0, 0, 0],
                weights: [255, 0, 0, 0],
            }));
    }
    section(&mut mesh, 0, 0);
    mesh.materials = vec![material(
        "default",
        "textures/test/bricks",
        BlendMode::Opaque,
    )];
    mesh.bones = vec![
        MeshBone {
            name: "root".to_owned(),
            parent: -1,
            ..MeshBone::default()
        },
        MeshBone {
            name: "top".to_owned(),
            parent: 0,
            position: [0.0, 0.0, 100.0],
            ..MeshBone::default()
        },
    ];
    compute_tangents(&mut mesh);
    mesh
}

/// The post's motions: its idle, in which its upper half leans 35 degrees
/// to the side. A post drawn straight isn't playing it.
fn post_motions() -> AnimationSet {
    let lean = 17.5f32.to_radians();
    let held = |rotation: [f32; 4], translation: [f32; 3]| AnimationTrack {
        rotations: vec![rotation],
        translations: vec![translation],
    };
    AnimationSet {
        tracks: vec!["root".to_owned(), "top".to_owned()],
        parts: Vec::new(),
        motions: vec![AnimationMotion {
            name: "idle".to_owned(),
            frames: 1,
            part_or_bone: 0xFFFF,
            tracks: vec![
                held([0.0, 0.0, 0.0, 1.0], [0.0; 3]),
                held([lean.sin(), 0.0, 0.0, lean.cos()], [0.0, 0.0, 100.0]),
            ],
            ..AnimationMotion::default()
        }],
    }
}

/// A box of a skinned model, all of it on one bone (cm, the converter's
/// space).
fn skinned_box(mesh: &mut Mesh, min: [f32; 3], max: [f32; 3], bone: u16) {
    let first = mesh.vertices.len();
    let ([x0, y0, z0], [x1, y1, z1]) = (min, max);
    let faces = [
        (
            [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            [0.0, 0.0, 1.0],
        ),
        (
            [[x0, y1, z0], [x1, y1, z0], [x1, y0, z0], [x0, y0, z0]],
            [0.0, 0.0, -1.0],
        ),
        (
            [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
            [-1.0, 0.0, 0.0],
        ),
        (
            [[x1, y0, z0], [x1, y0, z1], [x1, y1, z1], [x1, y1, z0]],
            [1.0, 0.0, 0.0],
        ),
        (
            [[x0, y0, z0], [x0, y0, z1], [x1, y0, z1], [x1, y0, z0]],
            [0.0, -1.0, 0.0],
        ),
        (
            [[x1, y1, z0], [x1, y1, z1], [x0, y1, z1], [x0, y1, z0]],
            [0.0, 1.0, 0.0],
        ),
    ];
    for (corners, normal) in faces {
        quad(mesh, corners, normal, 0.1);
    }
    mesh.skin
        .extend((first..mesh.vertices.len()).map(|_| NmeshSkin {
            bones: [bone, 0, 0, 0],
            weights: [255, 0, 0, 0],
        }));
}

/// The player's hands (`meshes/dynamics/test/test_hands`): a sleeve of brick
/// ahead of the eye, to its right and below it, on its arm bone, with the
/// bone that holds the gun at its end.
fn hands_model() -> Mesh {
    let mut mesh = Mesh::default();
    skinned_box(&mut mesh, [30.0, 4.0, -7.0], [55.0, 7.0, -4.0], 0);
    section(&mut mesh, 0, 0);
    mesh.materials = vec![material(
        "default",
        "textures/test/bricks",
        BlendMode::Opaque,
    )];
    mesh.bones = vec![
        MeshBone {
            name: "arm".to_owned(),
            parent: -1,
            ..MeshBone::default()
        },
        MeshBone {
            name: "hold".to_owned(),
            parent: 0,
            position: [55.0, 5.5, -4.0],
            ..MeshBone::default()
        },
    ];
    compute_tangents(&mut mesh);
    mesh
}

/// The gun in them (`meshes/dynamics/test/test_gun_hud`): a body and a grip
/// of metal on its root bone, and a silencer on a bone of its own, which
/// isn't shown as the gun has none on.
fn gun_model() -> Mesh {
    let mut mesh = Mesh::default();
    skinned_box(&mut mesh, [0.0, -1.0, 0.0], [20.0, 1.0, 3.5], 0);
    skinned_box(&mut mesh, [2.0, -1.0, -6.0], [6.0, 1.0, 0.0], 0);
    skinned_box(&mut mesh, [20.0, -1.6, -0.4], [32.0, 1.6, 3.9], 1);
    section(&mut mesh, 0, 0);
    mesh.materials = vec![material(
        "default",
        "textures/test/metal",
        BlendMode::Opaque,
    )];
    mesh.bones = vec![
        MeshBone {
            name: "wpn_body".to_owned(),
            parent: -1,
            ..MeshBone::default()
        },
        MeshBone {
            name: "wpn_silencer".to_owned(),
            parent: 0,
            position: [20.0, 0.0, 1.75],
            ..MeshBone::default()
        },
    ];
    compute_tangents(&mut mesh);
    mesh
}

/// A motion of one frame, holding each bone as given.
fn held_motion(name: &str, bones: &[([f32; 4], [f32; 3])]) -> AnimationMotion {
    AnimationMotion {
        name: name.to_owned(),
        frames: 1,
        part_or_bone: 0xFFFF,
        tracks: bones
            .iter()
            .map(|&(rotation, translation)| AnimationTrack {
                rotations: vec![rotation],
                translations: vec![translation],
            })
            .collect(),
        ..AnimationMotion::default()
    }
}

/// The hands' motion with the gun, `gun_idle`: the arm turned 8 degrees
/// about the way it points, so a sleeve drawn level isn't playing it.
fn hands_motions() -> AnimationSet {
    let roll = 4f32.to_radians();
    AnimationSet {
        tracks: vec!["arm".to_owned(), "hold".to_owned()],
        parts: Vec::new(),
        motions: vec![held_motion(
            "gun_idle",
            &[
                ([roll.sin(), 0.0, 0.0, roll.cos()], [0.0; 3]),
                ([0.0, 0.0, 0.0, 1.0], [55.0, 5.5, -4.0]),
            ],
        )],
    }
}

/// The gun's own motion, its `idle`, which it plays under any of the hands'.
fn gun_motions() -> AnimationSet {
    AnimationSet {
        tracks: vec!["wpn_body".to_owned(), "wpn_silencer".to_owned()],
        parts: Vec::new(),
        motions: vec![held_motion(
            "idle",
            &[
                ([0.0, 0.0, 0.0, 1.0], [0.0; 3]),
                ([0.0, 0.0, 0.0, 1.0], [20.0, 0.0, 1.75]),
            ],
        )],
    }
}

/// The game's configs for the player: an actor that starts with a gun and
/// its rounds, the hands, and the gun with its hud section. Made up, in the
/// form the games' are.
const PLAYER_CONFIGS: &str = concat!(
    "[inventory]\nmax_belt = 5\n[actor]\n[actor_condition]\n",
    "[actor_hud]\nvisual = dynamics\\test\\test_hands\nancor_0 = hold\n",
    "[bullet_manager]\ngravity_const = 9.81\nair_resistance_k = 1\nmin_bullet_speed = 3\n",
    "collision_energy_min = 0.8\ncollision_energy_max = 0.6\nhit_probability_max_dist = 3\n",
    "[test_ammo]\nclass = AMMO_S\ninv_grid_x = 0\nbox_size = 60\nk_dist = 1\nk_disp = 1\n",
    "visual = dynamics\\test\\test_ammo_box\nph_mass = 1\n",
    "k_hit = 1\nk_impulse = 1\nk_ap = 0.45\nimpair = 1\nbuck_shot = 1\n",
    "[test_gun]\nclass = WP_AK74\ninv_grid_x = 0\nslot = 2\nhud = test_gun_hud\n",
    "hit_power = 0.3\nhit_impulse = 100\nfire_distance = 200\nbullet_speed = 550\n",
    "rpm = 600\nammo_mag_size = 30\nammo_elapsed = 30\nfire_modes = 1, -1\n",
    "ammo_class = test_ammo\nfire_dispersion_base = 0.33\ncam_relax_speed = 10\n",
    "cam_dispersion = 1.0\ncam_max_angle = 50\ncam_max_angle_horz = 5\n",
    "cam_step_angle_horz = 0.35\nzoom_enabled = true\nscope_zoom_factor = 40\n",
    "scope_status = 0\nsilencer_status = 2\ngrenade_launcher_status = 0\n",
    "flame_particles = pfx\\test_flash\nfire_point = 0.22, 0.0, 0.02\n",
    "[test_gun_hud]\nitem_visual = dynamics\\test\\test_gun_hud\nattach_place_idx = 0\n",
    "hands_position = 0, 0, 0\nhands_orientation = 6, 0, 0\n",
    "item_position = 0, 0, 0\nitem_orientation = 0, 0, 0\n",
    "anm_show = gun_idle\nanm_hide = gun_idle\nanm_idle = gun_idle\n",
    "anm_shots = gun_idle\nanm_reload = gun_idle\n",
);

/// The actor's character, as the games' character_desc_general.xml has it:
/// what a new game starts it with.
const ACTOR_CHARACTER: &str = concat!(
    "<xml>\n<specific_character id=\"actor\">\n<name>Tester</name>\n",
    "<supplies>[spawn] \\n test_gun \\n test_ammo = 2</supplies>\n",
    "</specific_character>\n</xml>\n",
);

/// The keys the weapon is worked by, as the games' default_controls.ltx has
/// them.
const CONTROLS: &str = concat!(
    "bind wpn_fire mouse1\nbind wpn_zoom mouse2\nbind wpn_reload kR\n",
    "bind wpn_1 k1\nbind wpn_2 k2\nbind wpn_3 k3\n",
);

/// A level.spawn packet as X-Ray writes one (`CSE_Abstract::Spawn_Write`):
/// its section and name, where it is in X-Ray's space (metres) and how it's
/// turned (radians: pitch, yaw, roll), then a physic object's state holding
/// its model.
fn spawn_packet(
    id: u16,
    section: &str,
    position: [f32; 3],
    angles: [f32; 3],
    model: &str,
) -> Vec<u8> {
    let mut out = 1u16.to_le_bytes().to_vec(); // M_SPAWN
    for text in [section, section] {
        out.extend(text.as_bytes());
        out.push(0);
    }
    out.extend([0, 0xFE]); // the game id and RP
    for value in position.iter().chain(&angles) {
        out.extend(value.to_le_bytes());
    }
    // Respawn time, id, parent, phantom, flags (M_SPAWN_VERSION), version,
    // game type, script version, client data size and spawn id.
    for value in [0u16, id, 0xFFFF, 0xFFFF, 1 << 5, 128, 1, 12, 0, id] {
        out.extend(value.to_le_bytes());
    }
    // The state of a physic object (`CSE_ALifeObjectPhysic`), as version 128
    // has it: the A-Life object, the visual, the skeleton's flags (active, for
    // what starts above the ground: it falls at once), then a skeleton shell of
    // 10 kg with no fixed bones.
    let awake = u8::from(position[1] > 0.0);
    let state = [
        &[0u8; 18][..],
        b"\0",
        &[0xFF; 8],
        model.as_bytes(),
        b"\0\0",
        &[0, awake, 0xFF, 0xFF],
        &3u32.to_le_bytes(),
        &10.0f32.to_le_bytes(),
        b"\0",
    ]
    .concat();
    out.extend(((state.len() + 2) as u16).to_le_bytes());
    out.extend(state);
    out
}

/// level.spawn: the player, 2 m behind the middle looking at the box, three
/// crates to its left, one of them turned, the skinned post to its right, and
/// a box of ammunition lying between the player and the post.
fn level_spawn() -> Vec<u8> {
    [
        chunk(0, &spawn_packet(0, "actor", [0.0, 0.0, -2.0], [0.0; 3], "")),
        chunk(
            1,
            &spawn_packet(
                1,
                "test_crate",
                [-2.5, 0.0, 4.0],
                [0.0; 3],
                "dynamics\\test\\test_crate",
            ),
        ),
        chunk(
            2,
            &spawn_packet(
                2,
                "test_crate",
                [-2.5, 0.8, 4.0],
                [0.0, 0.5, 0.0],
                "dynamics\\test\\test_crate",
            ),
        ),
        chunk(
            3,
            &spawn_packet(
                3,
                "test_crate",
                [-3.5, 0.0, 4.6],
                [0.0, 0.3, 0.0],
                "dynamics\\test\\test_crate",
            ),
        ),
        chunk(
            4,
            &spawn_packet(
                4,
                "test_post",
                [2.5, 0.0, 3.0],
                [0.0; 3],
                "dynamics\\test\\test_post",
            ),
        ),
        chunk(
            5,
            &spawn_packet(
                5,
                "test_ammo",
                [1.2, 0.0, 2.5],
                [0.0, 0.4, 0.0],
                "dynamics\\test\\test_ammo_box",
            ),
        ),
    ]
    .concat()
}

/// X-Ray's `*_bump` of a height field (0..1 of a side, from 0..1): the
/// normal in A, B and G, the gloss's square root in R.
fn bump(
    side: u32,
    height: impl Fn(u32, u32) -> f32,
    gloss: impl Fn(u32, u32) -> f32,
) -> TextureImage {
    let at = |x: i64, y: i64| {
        height(
            x.rem_euclid(i64::from(side)) as u32,
            y.rem_euclid(i64::from(side)) as u32,
        )
    };
    texture(side, |x, y| {
        let (x, y) = (i64::from(x), i64::from(y));
        let dx = (at(x + 1, y) - at(x - 1, y)) * 2.0;
        let dy = (at(x, y + 1) - at(x, y - 1)) * 2.0;
        let length = (dx * dx + dy * dy + 1.0).sqrt();
        let unit = |n: f32| ((n / length * 0.5 + 0.5) * 255.0).round() as u8;
        let shine = (gloss(x as u32, y as u32).sqrt() * 255.0) as u8;
        [shine, unit(1.0), unit(dy), unit(-dx)]
    })
}

/// An X-Ray chunk: its id, size and data.
fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
    let mut out = id.to_le_bytes().to_vec();
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// level.details: tufts of grass on the flat ground, in a grid of 20 x 20
/// slots of 2 m over the level, away from the box, the hill and the pond.
/// X-Ray's detail objects are in its own space: metres, Y up.
fn level_details() -> Vec<u8> {
    let mut object = b"details\\blend\0test_grass_blades\0".to_vec();
    object.extend(0u32.to_le_bytes()); // sways in the wind
    object.extend(0.8f32.to_le_bytes());
    object.extend(1.2f32.to_le_bytes());
    // Two crossed cards of 0.5 x 0.4 m.
    let vertices: [[f32; 5]; 8] = [
        [-0.25, 0.0, 0.0, 0.0, 1.0],
        [0.25, 0.0, 0.0, 1.0, 1.0],
        [0.25, 0.4, 0.0, 1.0, 0.0],
        [-0.25, 0.4, 0.0, 0.0, 0.0],
        [0.0, 0.0, -0.25, 0.0, 1.0],
        [0.0, 0.0, 0.25, 1.0, 1.0],
        [0.0, 0.4, 0.25, 1.0, 0.0],
        [0.0, 0.4, -0.25, 0.0, 0.0],
    ];
    let indices: [u16; 12] = [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7];
    object.extend((vertices.len() as u32).to_le_bytes());
    object.extend((indices.len() as u32).to_le_bytes());
    object.extend(
        vertices
            .iter()
            .flatten()
            .flat_map(|value| value.to_le_bytes()),
    );
    object.extend(indices.iter().flat_map(|index| index.to_le_bytes()));

    let (offset, size) = (10i32, 20u32);
    let mut header = Vec::new();
    for value in [3u32, 1, offset as u32, offset as u32, size, size] {
        header.extend(value.to_le_bytes());
    }
    let ([px, py], pond_radius, _, _) = POND;
    let mut slots = Vec::new();
    // X-Ray's slot (x, z) is our (y, x): rows of z, each of x.
    for sx in -offset..size as i32 - offset {
        for sy in -offset..size as i32 - offset {
            let (x0, y0) = (sx as f32 * 200.0, sy as f32 * 200.0);
            let (cx, cy) = (x0 + 100.0, y0 + 100.0);
            let corners = [
                (0.0, 0.0),
                (200.0, 0.0),
                (0.0, 200.0),
                (200.0, 200.0),
                (100.0, 100.0),
            ]
            .map(|(dx, dy)| height(x0 + dx, y0 + dy));
            let low = corners.iter().copied().fold(f32::INFINITY, f32::min);
            let high = corners.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let by_box = (cx - 800.0).abs() < 300.0 && cy.abs() < 300.0;
            let by_pond = (cx - px).hypot(cy - py) < pond_radius * 1.5;
            let grassy = !by_box && !by_pond && high < 20.0;
            // The base in 0.2 m steps from -200 m, the height in 0.1 m steps.
            let base = ((low / 100.0 + 200.0) / 0.2).floor() as u32;
            let tall = (((high - low) / 100.0 + 0.3) / 0.1).ceil().min(255.0) as u32;
            let ids = if grassy { [0u32, 63, 63, 63] } else { [63; 4] };
            let lo = base | (tall << 12) | (ids[0] << 20) | (ids[1] << 26);
            let hi = ids[2] | (ids[3] << 6) | (15 << 12) | (5 << 16);
            slots.extend(lo.to_le_bytes());
            slots.extend(hi.to_le_bytes());
            let palette: u16 = if grassy { 0xFFFF } else { 0 };
            for part in [palette, 0, 0, 0] {
                slots.extend(part.to_le_bytes());
            }
        }
    }
    [
        chunk(0, &header),
        chunk(1, &chunk(0, &object)),
        chunk(2, &slots),
    ]
    .concat()
}

/// gamemtl.xr with one game material, earth (id 1), for the collision.
fn game_materials() -> Vec<u8> {
    let main = [&1u32.to_le_bytes()[..], b"materials\\earth\0"].concat();
    let earth = [chunk(0x1000, &main), chunk(0x1001, &0u32.to_le_bytes())].concat();
    chunk(0x1002, &chunk(0, &earth))
}

fn push_domain(out: &mut Vec<u8>, kind: u32, p1: [f32; 3], p2: [f32; 3]) {
    out.extend(kind.to_le_bytes());
    for v in p1.into_iter().chain(p2).chain([0.0; 10]) {
        out.extend(v.to_le_bytes());
    }
}

/// A synthetic `particles.xr` with a looping ember column (`pfx\test_embers`,
/// grouped as `zones\test_brazier` with level collision enabled) and a brief
/// muzzle flash (`pfx\test_flash`).
fn particles_xr() -> Vec<u8> {
    let make_effect = |name: &str,
                       box_half: f32,
                       vel_min: [f32; 3],
                       vel_max: [f32; 3],
                       size: f32,
                       colour: [f32; 3],
                       rate: f32,
                       max_age: f32,
                       max_particles: u32,
                       flags: u32,
                       time_limit: Option<f32>| {
        let mut actions = Vec::new();
        actions.extend(3u32.to_le_bytes());
        // Source
        actions.extend(PA_SOURCE.to_le_bytes());
        actions.extend((PAction::ALLOW_ROTATE | (1 << 29)).to_le_bytes());
        actions.extend(PA_SOURCE.to_le_bytes());
        push_domain(
            &mut actions,
            PD_BOX,
            [-box_half, 0.05, -box_half],
            [box_half, 0.25, box_half],
        );
        push_domain(&mut actions, PD_BOX, vel_min, vel_max);
        push_domain(&mut actions, PD_POINT, [0.0; 3], [0.0; 3]);
        push_domain(&mut actions, PD_POINT, [size, size, size], [0.0; 3]);
        push_domain(&mut actions, PD_POINT, colour, [0.0; 3]);
        for f in [0.9f32, rate, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0] {
            actions.extend(f.to_le_bytes());
        }
        // Move
        actions.extend(PA_MOVE.to_le_bytes());
        actions.extend(0u32.to_le_bytes());
        actions.extend(PA_MOVE.to_le_bytes());
        // KillOld
        actions.extend(PA_KILL_OLD.to_le_bytes());
        actions.extend(0u32.to_le_bytes());
        actions.extend(PA_KILL_OLD.to_le_bytes());
        actions.extend(max_age.to_le_bytes());
        actions.extend(0u32.to_le_bytes());

        let mut def = Vec::new();
        def.extend(chunk(1, &1u16.to_le_bytes()));
        def.extend(chunk(2, format!("{name}\0").as_bytes()));
        def.extend(chunk(3, &max_particles.to_le_bytes()));
        def.extend(chunk(4, &actions));
        def.extend(chunk(5, &(ParticleEffectDef::SPRITE | flags).to_le_bytes()));
        def.extend(chunk(7, b"particles\\alpha_add\0pfx\\test_ember\0"));
        if let Some(limit) = time_limit {
            def.extend(chunk(8, &limit.to_le_bytes()));
        }
        if flags & ParticleEffectDef::COLLISION != 0 {
            let mut col = Vec::with_capacity(12);
            for v in [0.7f32, 0.4, 0.01] {
                col.extend(v.to_le_bytes());
            }
            def.extend(chunk(0x21, &col));
        }
        def
    };

    let effects = [
        chunk(
            0,
            &make_effect(
                "pfx\\test_embers",
                0.25,
                [-0.18, 0.85, -0.18],
                [0.18, 1.5, 0.18],
                0.38,
                [1.0, 0.65, 0.2],
                22.0,
                1.5,
                40,
                ParticleEffectDef::COLLISION,
                None,
            ),
        ),
        chunk(
            1,
            &make_effect(
                "pfx\\test_flash",
                0.03,
                [-0.1, -0.1, 0.8],
                [0.1, 0.2, 1.8],
                0.22,
                [1.0, 0.8, 0.35],
                60.0,
                0.12,
                8,
                ParticleEffectDef::TIME_LIMIT,
                Some(0.08),
            ),
        ),
    ]
    .concat();

    let mut items = Vec::new();
    items.extend(1u32.to_le_bytes());
    items.extend_from_slice(b"pfx\\test_embers\0\0\0\0");
    items.extend(0.0f32.to_le_bytes());
    items.extend(0.0f32.to_le_bytes());
    items.extend((ParticleGroupItem::ENABLED | ParticleGroupItem::DEFERRED_STOP).to_le_bytes());
    let group = [
        chunk(1, &3u16.to_le_bytes()),
        chunk(2, b"zones\\test_brazier\0"),
        chunk(4, &items),
    ]
    .concat();

    [chunk(3, &effects), chunk(4, &chunk(0, &group))].concat()
}

/// `level.ps_static`: one ember brazier standing at `(-1.0, 0.35, 3.2)` in
/// X-Ray metres, in front of the player start between the crates and the box.
fn level_ps_static() -> Vec<u8> {
    let mut entry = 0xFFFFu16.to_le_bytes().to_vec();
    entry.extend_from_slice(b"zones\\test_brazier\0");
    let matrix: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        -1.0, 0.35, 3.2, 1.0,
    ];
    for v in matrix {
        entry.extend(v.to_le_bytes());
    }
    [chunk(0, &1u32.to_le_bytes()), chunk(1, &entry)].concat()
}

/// The collision: the terrain and the box, of earth. All in the cell of
/// (0, 0): the surfaces look into a neighbouring cell for 30 m.
fn collision() -> Mesh {
    let mut mesh = Mesh::default();
    terrain(&mut mesh);
    brick_box(&mut mesh);
    section(&mut mesh, 0, 0);
    mesh.materials = vec![material("gamemtl:1", "", BlendMode::Opaque)];
    mesh
}

/// shaders.xr with X-Ray's terrain blender (CLSID "BmmDold " reversed), its
/// name, then its detail textures as the R2 properties.
fn shaders_xr(name: &str, details: [&str; 4]) -> Vec<u8> {
    let mut bytes = b" dloDmmB".to_vec();
    bytes.extend(name.as_bytes());
    bytes.push(0);
    bytes.extend([0u8; 16]);
    for (prop, detail) in ["R2-R", "R2-G", "R2-B", "R2-A"].iter().zip(details) {
        for text in [*prop, detail] {
            bytes.extend(text.as_bytes());
            bytes.push(0);
        }
    }
    bytes
}

fn bounds(mesh: &Mesh) -> ([f32; 3], [f32; 3]) {
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for v in &mesh.vertices {
        for k in 0..3 {
            min[k] = min[k].min(v.position[k]);
            max[k] = max[k].max(v.position[k]);
        }
    }
    (min, max)
}

fn write(path: &Path, bytes: &[u8]) {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).expect("can't make the folder");
    }
    fs::write(path, bytes).expect("can't write the file");
}

fn main() {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: make_test_level <folder>");
        std::process::exit(2);
    };
    let game = Path::new(&out).join("test_game");

    // The textures, with their roles.
    let mut textures: Vec<(String, TextureImage, TextureRole)> = Vec::new();
    let mut add = |key: &str, image: TextureImage, role: TextureRole| {
        textures.push((key.to_owned(), image, role));
    };
    // The terrain's colour map: grassy, browner by the pond and greyer on the
    // hill.
    let side = 256;
    let place = |x: u32, y: u32| {
        let to_cm = |t: u32| -HALF + (t as f32 + 0.5) / side as f32 * 2.0 * HALF;
        (to_cm(x), HALF - (y as f32 + 0.5) / side as f32 * 2.0 * HALF)
    };
    add(
        "levels/test/terrain/test_terrain",
        texture(side, |x, y| {
            let n = noise(x / 4, y / 4);
            let (cx, cy) = place(x, y);
            let (hill, pond) = (
                (height(cx, cy) / 900.0).max(0.0),
                (-height(cx, cy) / 200.0).max(0.0),
            );
            let mix = |a: f32, b: f32, t: f32| (a + (b - a) * t.clamp(0.0, 1.0)) as u8;
            [
                mix(105.0 + n * 20.0, 130.0, hill + pond),
                mix(120.0 + n * 20.0, 115.0, hill + pond),
                mix(80.0 + n * 15.0, 100.0, hill),
                255,
            ]
        }),
        TextureRole::Diffuse,
    );
    // Its mask: grass, stone on the hill, earth by the pond, moss in patches.
    add(
        "levels/test/terrain/test_terrain_mask",
        texture(side, |x, y| {
            let (cx, cy) = place(x, y);
            let stone = (height(cx, cy) / 300.0).clamp(0.0, 1.0);
            let earth = (-height(cx, cy) / 40.0).clamp(0.0, 1.0);
            let moss = (noise(x / 32, y / 32) - 0.6).max(0.0) * 2.5 * (1.0 - stone);
            let grass = (1.0 - stone - earth - moss).max(0.0);
            let total = grass + stone + earth + moss;
            let byte = |w: f32| (w / total * 255.0).round() as u8;
            [byte(grass), byte(stone), byte(earth), byte(moss)]
        }),
        TextureRole::Mask,
    );
    // The four details, about mid grey (the terrain is 2 x colour x detail),
    // and their bumps.
    let details: [(&str, [f32; 3], u32); 4] = [
        ("grass", [120.0, 135.0, 110.0], 4),
        ("stone", [130.0, 128.0, 125.0], 16),
        ("earth", [135.0, 122.0, 110.0], 8),
        ("moss", [110.0, 135.0, 105.0], 2),
    ];
    for (name, colour, grain) in details {
        let roughness = move |x: u32, y: u32| noise(x / grain, y / grain) * 0.7 + noise(x, y) * 0.3;
        add(
            &format!("textures/detail/test_{name}"),
            texture(side, |x, y| {
                let n = roughness(x, y) - 0.5;
                colour
                    .map(|c| (c + n * 50.0) as u8)
                    .into_iter()
                    .chain([255])
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap()
            }),
            TextureRole::Detail,
        );
        add(
            &format!("textures/detail/test_{name}_bump"),
            bump(side, roughness, |_, _| 0.1),
            TextureRole::Bump,
        );
    }
    // Bricks, with their bump: the mortar sunk between them, the bricks a
    // little shiny.
    let mortar = |x: u32, y: u32| {
        let shift = if (y / 32).is_multiple_of(2) { 0 } else { 32 };
        y % 32 < 3 || (x + shift) % 64 < 3
    };
    add(
        "textures/test/bricks",
        texture(side, |x, y| {
            if mortar(x, y) {
                [180, 175, 165, 255]
            } else {
                let n = (noise(x, y) * 30.0) as u8;
                [140 + n, 60 + n / 2, 45 + n / 2, 255]
            }
        }),
        TextureRole::Diffuse,
    );
    add(
        "textures/test/bricks_bump",
        bump(
            side,
            |x, y| {
                if mortar(x, y) {
                    0.0
                } else {
                    0.4 + noise(x, y) * 0.05
                }
            },
            |x, y| if mortar(x, y) { 0.0 } else { 0.6 },
        ),
        TextureRole::Bump,
    );
    add(
        "textures/test/bricks_bump#",
        texture(side, |_, _| [128, 128, 128, 128]),
        TextureRole::BumpError,
    );
    // The gun's metal: dark and brushed.
    add(
        "textures/test/metal",
        texture(64, |x, y| {
            let n = (noise(x / 8, y) * 25.0) as u8;
            [50 + n, 55 + n, 65 + n, 255]
        }),
        TextureRole::Diffuse,
    );
    // Leaves: green blobs, the rest cut away.
    add(
        "textures/test/leaves",
        texture(side, |x, y| {
            let n = noise(x / 16, y / 16) * 0.6 + noise(x / 4, y / 4) * 0.4;
            let edge = (y as f32 / side as f32 - 0.5).abs() * 0.6;
            let alpha = if n > 0.35 + edge { 255 } else { 0 };
            [
                (50.0 + n * 40.0) as u8,
                (90.0 + n * 60.0) as u8,
                (35.0 + n * 20.0) as u8,
                alpha,
            ]
        }),
        TextureRole::Diffuse,
    );
    // Grass blades: thin green strokes, the rest cut away.
    add(
        "levels/test/test_grass_blades",
        texture(64, |x, y| {
            let blade = noise(x / 3, 0) * 0.6 + 0.2;
            let tall = 1.0 - y as f32 / 64.0;
            let alpha = if (x % 6) < 2 && tall < blade + 0.3 {
                255
            } else {
                0
            };
            [
                (60.0 + blade * 40.0) as u8,
                (110.0 + blade * 60.0) as u8,
                40,
                alpha,
            ]
        }),
        TextureRole::Diffuse,
    );
    // Glass: pale, mostly clear.
    add(
        "textures/test/glass",
        texture(side, |_, _| [200, 220, 225, 70]),
        TextureRole::Diffuse,
    );
    // Water (Unreal's water doesn't draw it, but levels have one).
    add(
        "textures/water/test_water",
        texture(side, |x, y| {
            let n = (noise(x / 8, y / 8) * 20.0) as u8;
            [40 + n, 60 + n, 55 + n, 160]
        }),
        TextureRole::Diffuse,
    );
    // Soft glowing ember disc for `particles.xr`.
    add(
        "textures/pfx/test_ember",
        texture(64, |x, y| {
            let dx = (x as f32 + 0.5) / 32.0 - 1.0;
            let dy = (y as f32 + 0.5) / 32.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt();
            let glow = (1.0 - r).clamp(0.0, 1.0).powi(2);
            [
                255,
                (190.0 + 65.0 * glow) as u8,
                (80.0 + 140.0 * glow) as u8,
                (glow * 255.0) as u8,
            ]
        }),
        TextureRole::Diffuse,
    );

    // The sky by day and at dusk, and the clouds: soft white blobs, which
    // repeat at the texture's edges as the game's do.
    add(
        "textures/sky/test_sky",
        cube(
            64,
            sky(
                [200.0, 215.0, 230.0],
                [70.0, 125.0, 210.0],
                [120.0, 115.0, 105.0],
            ),
        ),
        TextureRole::Sky,
    );
    add(
        "textures/sky/test_sky_dusk",
        cube(
            64,
            sky(
                [235.0, 150.0, 90.0],
                [60.0, 70.0, 120.0],
                [60.0, 50.0, 45.0],
            ),
        ),
        TextureRole::Sky,
    );
    add(
        "textures/sky/test_clouds",
        texture(128, |x, y| {
            let blob = smooth_noise(x, y, 32, 4) * 0.6
                + smooth_noise(x, y, 8, 16) * 0.3
                + smooth_noise(x, y, 2, 64) * 0.1;
            let alpha = ((blob - 0.45) * 2.5).clamp(0.0, 1.0);
            [235, 235, 240, (alpha * 255.0) as u8]
        }),
        TextureRole::Sky,
    );

    let mut index = Vec::new();
    for (key, image, role) in &textures {
        write(&game.join(format!("{key}.ntex")), &write_ntex(image, *role));
        let bump = if key == "textures/test/bricks" {
            ", \"bump\": \"textures/test/bricks_bump\""
        } else {
            ""
        };
        index.push(format!(
            "    \"{key}\": {{\"file\": \"{key}.ntex\", \"format\": \"RGBA8\", \"source\": \
             \"A8R8G8B8\", \"kind\": \"{}\", \"width\": {}, \"height\": {}, \"mips\": {}, \
             \"role\": \"{}\", \"srgb\": {}, \"alpha\": true{bump}}}",
            if image.kind == TextureKind::Cube {
                "cube"
            } else {
                "2d"
            },
            image.width,
            image.height,
            image.mips.len(),
            role.name(),
            is_srgb_role(*role)
        ));
    }
    write(
        &game.join("textures.json"),
        format!(
            "{{\n  \"format\": \"noolith-textures\",\n  \"version\": 1,\n  \"game\": \"test\",\n  \
             \"edition\": \"original\",\n  \"textures\": {{\n{}\n  }}\n}}\n",
            index.join(",\n")
        )
        .as_bytes(),
    );
    write(
        &game.join("shaders.xr"),
        &shaders_xr(
            "terrain\\test_terrain",
            [
                "detail\\test_grass",
                "detail\\test_stone",
                "detail\\test_earth",
                "detail\\test_moss",
            ],
        ),
    );

    write(&game.join("gamemtl.xr"), &game_materials());
    write(&game.join("particles.xr"), &particles_xr());

    // The level.
    let level = game.join("levels").join("test");
    write(&level.join("level.details"), &level_details());
    write(&level.join("level.ps_static"), &level_ps_static());
    write(
        &level.join("collision_0_0.nmesh"),
        &write_nmesh(&collision()),
    );
    let mesh = cell();
    let (min, max) = bounds(&mesh);
    write(&level.join("cell_0_0.nmesh"), &write_nmesh(&mesh));
    write(&level.join("level.spawn"), &level_spawn());
    write(
        &game.join("meshes/dynamics/test/test_crate.nmesh"),
        &write_nmesh(&crate_model()),
    );
    write(
        &game.join("meshes/dynamics/test/test_ammo_box.nmesh"),
        &write_nmesh(&ammo_box_model()),
    );
    // The skinned post, its motions, and the indexes that say it has them.
    write(
        &game.join("meshes/dynamics/test/test_post.nmesh"),
        &write_nmesh(&post_model()),
    );
    write(
        &game.join("meshes/dynamics/test/test_post.nanim"),
        &write_nanim(&post_motions()),
    );
    // The player's hands and the gun in them, with their motions.
    let skinned = [
        ("test_post", post_model(), post_motions()),
        ("test_hands", hands_model(), hands_motions()),
        ("test_gun_hud", gun_model(), gun_motions()),
    ];
    for (name, model, motions) in &skinned[1..] {
        let file = game.join(format!("meshes/dynamics/test/{name}"));
        write(&file.with_extension("nmesh"), &write_nmesh(model));
        write(&file.with_extension("nanim"), &write_nanim(motions));
    }
    let models: Vec<String> = skinned
        .iter()
        .map(|(name, _, _)| format!("  \"meshes/dynamics/test/{name}\": {{\"skinned\": true}}"))
        .collect();
    write(
        &game.join("models.json"),
        format!(
            "{{\"format\": \"noolith-models\", \"models\": {{\n  \
             \"meshes/dynamics/test/test_crate\": {{\"skinned\": false}},\n  \
             \"meshes/dynamics/test/test_ammo_box\": {{\"skinned\": false}},\n{}\n}}}}\n",
            models.join(",\n")
        )
        .as_bytes(),
    );
    let sets: Vec<String> = skinned
        .iter()
        .map(|(name, _, _)| {
            format!(
                "  \"meshes/dynamics/test/{name}\": {{\"file\": \
                 \"meshes/dynamics/test/{name}.nanim\"}}"
            )
        })
        .collect();
    write(
        &game.join("animations.json"),
        format!(
            "{{\"format\": \"noolith-animations\", \"version\": 2, \"fps\": 30, \"sets\": \
             {{\n{}\n}}}}\n",
            sets.join(",\n")
        )
        .as_bytes(),
    );
    let json = format!(
        "{{\"format\": \"noolith-level\", \"version\": 1, \"name\": \"test\", \"xrlcVersion\": 14, \
         \"cells\": [{{\"mesh\": \"cell_0_0.nmesh\", \"triangles\": {}, \"min\": {:?}, \"max\": \
         {:?}}}], \"trees\": [], \"collision\": [\"collision_0_0.nmesh\"], \"lights\": [{{\"type\": 3, \"color\": [1, 1, \
         1], \"position\": [0, 0, 0], \"direction\": [0.3, 0.5, -0.8], \"range\": 0, \
         \"controller\": 1}}, {{\"type\": 1, \"color\": [2.0, 1.6, 1.0], \"position\": [600, \
         300, 250], \"direction\": [0, 0, -1], \"range\": 800, \"controller\": 2}}]}}\n",
        mesh.indices.len() / 3,
        min,
        max
    );
    write(&level.join("level.json"), json.as_bytes());

    // The weather: night, dawn, the day and dusk, and a clock that starts in
    // the afternoon.
    let configs = game.join("configs");
    let weather = [
        hour("00:00:00", "test_sky_dusk", [0.0; 3], 0.08, 0.15, 0.3),
        hour("06:00:00", "test_sky_dusk", [0.9, 0.6, 0.4], 0.25, 0.6, 0.4),
        hour("12:00:00", "test_sky", [1.0, 0.97, 0.9], 0.45, 0.85, 0.5),
        hour("16:00:00", "test_sky", [1.0, 0.92, 0.8], 0.42, 0.8, 0.6),
        hour(
            "20:00:00",
            "test_sky_dusk",
            [0.8, 0.45, 0.25],
            0.2,
            0.55,
            0.4,
        ),
    ]
    .concat();
    write(
        &configs.join("environment/weathers/default_clear.ltx"),
        weather.as_bytes(),
    );
    // The crates are physic objects: the physics moves them. Then the player:
    // its things, its hands and its gun, and the keys that work it.
    write(
        &configs.join("system.ltx"),
        format!("[test_crate]\nclass = O_PHYS_S\n{PLAYER_CONFIGS}").as_bytes(),
    );
    write(
        &configs.join("gameplay/character_desc_general.xml"),
        ACTOR_CHARACTER.as_bytes(),
    );
    write(&configs.join("default_controls.ltx"), CONTROLS.as_bytes());
    write(
        &configs.join("alife.ltx"),
        b"[alife]\ntime_factor = 10\nstart_time = 15:00:00\n",
    );
    println!("wrote {}", game.display());
}
