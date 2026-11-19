//! Writes a small made-up converted game, `test_game`, with one level,
//! `test`, for checking the game's drawing where the games' own data can't
//! go: on the CI runners. Nothing in it comes from the games. Every texture is
//! drawn here, and every mesh is built here.
//!
//! `cargo run -p noolith-game --example make_test_level -- <folder>`, in
//! `Rust`, writes `<folder>/test_game`. Then
//! `noolith-bevy --data <folder> test_game test` loads it.
//!
//! The level is a flat square of ground, 40 m across, with a box standing on
//! it, under the sun. It is in the converter's space, as the converter writes
//! levels: centimetres, X forward, Y right, Z up, and triangles clockwise seen
//! from their front.

use std::fs;
use std::path::Path;

use noolith_data::mesh::{
    BlendMode, Mesh, MeshMaterial, NmeshSection, NmeshVertex, compute_tangents, write_nmesh,
};
use noolith_data::texture::{
    NtexMip, PixelFormat, TextureImage, TextureKind, TextureRole, write_ntex,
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

/// A cheap repeatable noise in 0..1.
fn noise(x: u32, y: u32) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h >> 8) as f32 / (1u32 << 24) as f32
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

/// A quad of four corners in order round it, its front where (b - a) x
/// (d - a) points: two clockwise triangles, as the converter writes them.
fn quad(mesh: &mut Mesh, corners: [[f32; 3]; 4], normal: [f32; 3], repeat: f32) {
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

/// The ground and the box, one cell.
fn cell() -> Mesh {
    let mut mesh = Mesh::default();
    let up = [0.0, 0.0, 1.0];
    let l = 2000.0;
    quad(
        &mut mesh,
        [[-l, -l, 0.0], [l, -l, 0.0], [l, l, 0.0], [-l, l, 0.0]],
        up,
        8.0,
    );
    section(&mut mesh, 0, 0);

    // A box of 2 m, 8 m ahead.
    let first = mesh.indices.len() as u32;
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
        quad(&mut mesh, corners, normal, 1.0);
    }
    section(&mut mesh, first, 1);

    mesh.materials = vec![
        material("default", "textures/test/ground", BlendMode::Opaque),
        material("default", "textures/test/bricks", BlendMode::Opaque),
    ];
    compute_tangents(&mut mesh);
    mesh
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

    // The textures: grassy ground, and bricks.
    let ground = texture(256, |x, y| {
        let n = noise(x, y) * 0.3 + noise(x / 8, y / 8) * 0.7;
        [
            (60.0 + n * 50.0) as u8,
            (85.0 + n * 60.0) as u8,
            (40.0 + n * 30.0) as u8,
            255,
        ]
    });
    let bricks = texture(256, |x, y| {
        let row = y / 32;
        let shift = if row % 2 == 0 { 0 } else { 32 };
        let mortar = y % 32 < 3 || (x + shift) % 64 < 3;
        if mortar {
            [180, 175, 165, 255]
        } else {
            let n = (noise(x, y) * 30.0) as u8;
            [140 + n, 60 + n / 2, 45 + n / 2, 255]
        }
    });
    let mut index = Vec::new();
    for (key, image) in [
        ("textures/test/ground", &ground),
        ("textures/test/bricks", &bricks),
    ] {
        write(
            &game.join(format!("{key}.ntex")),
            &write_ntex(image, TextureRole::Diffuse),
        );
        index.push(format!(
            "    \"{key}\": {{\"file\": \"{key}.ntex\", \"format\": \"RGBA8\", \"source\": \
             \"A8R8G8B8\", \"kind\": \"2d\", \"width\": 256, \"height\": 256, \"mips\": 9, \
             \"role\": \"diffuse\", \"srgb\": true, \"alpha\": true}}"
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

    // The level.
    let level = game.join("levels").join("test");
    let mesh = cell();
    let (min, max) = bounds(&mesh);
    write(&level.join("cell_0_0.nmesh"), &write_nmesh(&mesh));
    let json = format!(
        "{{\"format\": \"noolith-level\", \"version\": 1, \"name\": \"test\", \"xrlcVersion\": 14, \
         \"cells\": [{{\"mesh\": \"cell_0_0.nmesh\", \"triangles\": {}, \"min\": {:?}, \"max\": \
         {:?}}}], \"trees\": [], \"collision\": [], \"lights\": [{{\"type\": 3, \"color\": [1, 1, \
         1], \"position\": [0, 0, 0], \"direction\": [0.3, 0.5, -0.8], \"range\": 0, \
         \"controller\": 1}}]}}\n",
        mesh.indices.len() / 3,
        min,
        max
    );
    write(&level.join("level.json"), json.as_bytes());
    println!("wrote {}", game.display());
}
