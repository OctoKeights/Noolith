//! What a converted material is drawn with: which of the base materials, its
//! textures, and how shiny it is. The port of the material choices of
//! `UNoolithAssetSubsystem` (NoolithAssetSubsystem.cpp:
//! `NormalizeTexturePath`, `LoadTextureIndex`, `FindBumpTexture`,
//! `LoadShaderIndex`, `MakeTerrainMaterial`, `GetMaterial`, `IsGround` and
//! `ApplyShininess`) and of the terrain's texture scale
//! (`ANoolithLevelActor`, NoolithLevelActor.cpp), on the `unreal-last`
//! branch. The base materials themselves (NoolithMaterialBuilder.cpp) are
//! noolith-bevy's.

use std::collections::HashMap;
use std::path::Path;

use noolith_data::json::parse_json;
use noolith_data::mesh::{BlendMode, MATERIAL_MODULATE, Mesh, MeshMaterial, NmeshSection};

/// The key a texture is kept under, from a game path ("Wood\\Wood_Board1.dds"):
/// the first of a list, in lower case, with forward slashes and without an
/// extension, under "textures/" unless it is a level's. `NormalizeTexturePath`.
pub fn normalize_texture_path(game_path: &str) -> String {
    // A shader's textures are a list, one per stage (CResourceManager::Create,
    // _ParseList): "pfx\pfx_anomaly_1,pfx\pfx_dist4". The first is the one drawn.
    let first = game_path.split(',').next().unwrap_or_default();
    let lower = first.to_lowercase().replace('\\', "/");
    let mut path = lower.trim().trim_start_matches('/');
    // fix_texture_name: X-Ray drops these extensions (particles name some
    // textures ".bmp").
    for extension in [".dds", ".tga", ".bmp", ".ogm", ".ntex"] {
        if let Some(stem) = path.strip_suffix(extension) {
            path = stem;
            break;
        }
    }
    if path.starts_with("textures/") || path.starts_with("levels/") {
        path.to_owned()
    } else {
        format!("textures/{path}")
    }
}

/// The key of the texture a material draws: the first of its list that isn't
/// empty (as `ParseIntoArray` keeps them). `None` if it has none.
pub fn texture_key(textures: &str) -> Option<String> {
    let first = textures.split(',').find(|entry| !entry.is_empty())?;
    let key = normalize_texture_path(first);
    (key != "textures/").then_some(key)
}

/// What textures.json says of the textures: their bump maps and their detail
/// textures' scale. `LoadTextureIndex`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextureIndex {
    bump: HashMap<String, String>,
    detail_scale: HashMap<String, f32>,
}

impl TextureIndex {
    /// The index of a converted game's folder; empty without a textures.json,
    /// or with one that isn't JSON (which is `Err`, to be reported).
    pub fn read(game_dir: &Path) -> Result<TextureIndex, String> {
        match std::fs::read(game_dir.join("textures.json")) {
            Ok(bytes) => TextureIndex::parse(&String::from_utf8_lossy(&bytes))
                .ok_or_else(|| "textures.json is not valid JSON".to_owned()),
            Err(_) => Ok(TextureIndex::default()),
        }
    }

    /// The index in textures.json's text, `None` if it isn't JSON.
    pub fn parse(text: &str) -> Option<TextureIndex> {
        let root = parse_json(text)?;
        let mut index = TextureIndex::default();
        let Some(textures) = root.find("textures") else {
            return Some(index);
        };
        for (key, entry) in textures.members() {
            if let Some(bump) = entry.find("bump").and_then(|bump| bump.as_str()) {
                index.bump.insert(key.clone(), bump.to_owned());
            }
            if let Some(scale) = entry.find("detailScale").and_then(|scale| scale.as_f64())
                && scale > 0.0
            {
                index.detail_scale.insert(key.clone(), scale as f32);
            }
        }
        Some(index)
    }

    /// The key of a texture's bump map (X-Ray's `*_bump`; its error map,
    /// `*_bump#`, is the same key with "#"). `FindBumpTexture`.
    pub fn bump(&self, texture: &str) -> Option<&str> {
        self.bump.get(texture).map(String::as_str)
    }

    /// How often a texture's detail textures repeat across it.
    pub fn detail_scale(&self, texture: &str) -> Option<f32> {
        self.detail_scale.get(texture).copied()
    }
}

/// The detail textures of `CBlender_BmmD` (Shadow of Chernobyl's shaders.xr
/// predates the R2 properties), for the terrain mask's R, G, B and A.
pub const DEFAULT_DETAILS: [&str; 4] = [
    "detail\\detail_grnd_grass",
    "detail\\detail_grnd_asphalt",
    "detail\\detail_grnd_earth",
    "detail\\detail_grnd_yantar",
];

/// The terrain shaders of shaders.xr, by name, with the detail textures of the
/// mask's four channels. `LoadShaderIndex`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TerrainShaders(HashMap<String, [String; 4]>);

impl TerrainShaders {
    /// The terrain shaders of a converted game's folder (none without a
    /// shaders.xr).
    pub fn read(game_dir: &Path) -> TerrainShaders {
        std::fs::read(game_dir.join("shaders.xr"))
            .map(|bytes| TerrainShaders::parse(&bytes))
            .unwrap_or_default()
    }

    /// shaders.xr (copied as is by the converter) holds the engine shaders'
    /// blender settings. X-Ray's terrain blender, BmmD (CLSID "BmmDold "
    /// stored reversed), keeps the detail textures of the terrain mask's
    /// channels as texture properties "R2-R", "R2-G", "R2-B" and "R2-A"
    /// (Blender_BmmD.cpp).
    pub fn parse(bytes: &[u8]) -> TerrainShaders {
        const CLSID: &[u8; 8] = b" dloDmmB";
        const PROPS: [&[u8; 5]; 4] = [b"R2-R\0", b"R2-G\0", b"R2-B\0", b"R2-A\0"];
        let find = |pattern: &[u8], from: usize, to: usize| -> Option<usize> {
            let to = to.min(bytes.len());
            (from..to.saturating_sub(pattern.len() - 1))
                .find(|&at| &bytes[at..at + pattern.len()] == pattern)
        };
        // The bytes up to a zero, at most `length` of them, each byte one
        // character (as Unreal's `static_cast<TCHAR>`).
        let read_string = |at: usize, length: usize| -> String {
            bytes
                .iter()
                .skip(at)
                .take(length)
                .take_while(|&&byte| byte != 0)
                .map(|&byte| char::from(byte))
                .collect()
        };
        let mut shaders = HashMap::new();
        let mut at = find(CLSID, 0, bytes.len());
        while let Some(start) = at {
            let next = find(CLSID, start + 8, bytes.len());
            let end = next.unwrap_or(bytes.len()).min(start + 4096);
            let name = read_string(start + 8, 128).to_lowercase();
            let details = std::array::from_fn(|channel| {
                let value = find(PROPS[channel], start, end)
                    .map(|prop| read_string(prop + 5, 64))
                    .unwrap_or_default();
                if value.is_empty() || value == "$null" {
                    DEFAULT_DETAILS[channel].to_owned()
                } else {
                    value
                }
            });
            if !name.is_empty() {
                shaders.insert(name, details);
            }
            at = next;
        }
        TerrainShaders(shaders)
    }

    /// The detail textures of a terrain shader, if it is one.
    pub fn get(&self, shader: &str) -> Option<&[String; 4]> {
        self.0.get(&shader.to_lowercase())
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Terrain and ground surfaces: the level's terrain shader or textures, and
/// the grnd_* textures. `IsGround`.
pub fn is_ground(material: &MeshMaterial) -> bool {
    let shader = material.shader.to_lowercase();
    let textures = material.textures.to_lowercase().replace('\\', "/");
    shader.contains("terrain")
        || shader.contains("earth")
        || textures.contains("terrain")
        || textures.starts_with("textures/grnd/")
        || textures.starts_with("grnd/")
}

/// How shiny converted surfaces are: the player's Shininess setting, and two
/// of Unreal's console variables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShininessSettings {
    /// `noolith.Shininess`: the strength of highlights (1 = the base
    /// materials' own).
    pub shininess: f32,
    /// `noolith.GroundShininess`: the same for the ground; 0 = fully matte.
    pub ground_shininess: f32,
    /// `noolith.Matte`: no highlights at all, whatever the two above say
    /// (water and glass keep theirs). Unreal's default.
    pub matte: bool,
}

impl Default for ShininessSettings {
    fn default() -> Self {
        ShininessSettings {
            shininess: 0.5,
            ground_shininess: 0.0,
            matte: true,
        }
    }
}

/// A surface's highlights: Unreal's specular (0.5 is a reflectance of 4%) and
/// roughness, for no gloss, full gloss and no bump map at all. X-Ray's gloss
/// (the bump map's red, squared) goes between the first two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shininess {
    pub specular_matte: f32,
    pub specular_glossy: f32,
    pub specular_no_bump: f32,
    pub roughness_matte: f32,
    pub roughness_glossy: f32,
}

impl Shininess {
    /// `ApplyShininess`. The base materials' defaults are a specular of 0.2
    /// and 0.5 (matte and glossy), and 0.35 without a bump map (0.1 for leaves
    /// and other alpha-tested surfaces, whose normals don't follow their
    /// shape); a roughness of 0.6 and 0.4. The settings scale the specular,
    /// and the ground also gets rougher as its shininess goes to 0.
    pub fn of(settings: ShininessSettings, ground: bool, masked: bool) -> Shininess {
        let scale = if settings.matte {
            0.0
        } else if ground {
            settings.ground_shininess.max(0.0)
        } else {
            settings.shininess.max(0.0)
        };
        let (roughness_matte, roughness_glossy) = if settings.matte {
            (1.0, 1.0)
        } else if ground {
            let shine = scale.clamp(0.0, 1.0);
            (lerp(1.0, 0.6, shine), lerp(1.0, 0.4, shine))
        } else {
            (0.6, 0.4)
        };
        Shininess {
            specular_matte: 0.2 * scale,
            specular_glossy: 0.5 * scale,
            specular_no_bump: if masked { 0.1 } else { 0.35 } * scale,
            roughness_matte,
            roughness_glossy,
        }
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// X-Ray's terrain (Blender_BmmD): the base colour map times four detail
/// textures blended by the terrain mask's channels.
#[derive(Clone, Debug, PartialEq)]
pub struct Terrain {
    /// Where the mask may be, in order: the base texture's key + "_mask", then
    /// the same name under textures/ (as X-Ray looks: in the level, then in
    /// textures\).
    pub masks: [String; 2],
    /// The detail textures of the mask's R, G, B and A.
    pub details: [String; 4],
    /// Their bump maps (no error maps: the terrain doesn't use them).
    pub detail_bumps: [String; 4],
    /// How often the details repeat across the base texture, with the
    /// player's Terrain detail repeat in.
    pub detail_scale: f32,
}

/// Which of the base materials a surface is drawn with.
#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// Opaque, alpha-tested or see-through, by the material's blend.
    Plain,
    /// Leaves (X-Ray's flora shaders, "flora\leaf_wave"; "trees\..." in the
    /// older games): alpha-tested, letting the sun through, so the side of a
    /// bush or crown turned from the sun isn't black.
    Foliage,
    /// See-through water ("effects\water", textures/water/).
    Water,
    /// See-through glass, windows and lenses.
    Glass,
    /// Static level wallmark or surface decal (`effects\wallmark*`, `MATERIAL_MODULATE`).
    Wallmark,
    Terrain(Box<Terrain>),
}

/// Visual shading mode for a dynamic `WallmarksEngine` decal texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallmarkStyle {
    /// Matte lit alpha-blended impact mark (bullet holes, scratches, scuffs).
    Alpha,
    /// Modulated surface darkening (`AlphaMode::Multiply` blast scorch / soot).
    Scorch,
    /// Lit alpha-blended blood splatter with wet lower roughness.
    Blood,
}

/// Classifies a wallmark texture path (`wm\wm_grenade`, `wm\wm_blood_1`,
/// `wm\wm_bullet_brick_1`) into its shading style.
pub fn wallmark_style(texture: &str) -> WallmarkStyle {
    let lower = texture.to_ascii_lowercase();
    if lower.contains("blood") {
        WallmarkStyle::Blood
    } else if lower.contains("grenade")
        || lower.contains("explode")
        || lower.contains("scorch")
        || lower.contains("burn")
    {
        WallmarkStyle::Scorch
    } else {
        WallmarkStyle::Alpha
    }
}

/// Smooth `[0, 1]` opacity factor of a dynamic wallmark at `age` seconds into
/// `ttl`, fading linearly across the final `fade_duration` seconds.
pub fn wallmark_fade(age: f32, ttl: f32, fade_duration: f32) -> f32 {
    if ttl <= 0.0 {
        return 1.0;
    }
    ((ttl - age.max(0.0)) / fade_duration.max(1e-3)).clamp(0.0, 1.0)
}

/// What a material is drawn with: its base material and textures.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialPlan {
    pub surface: Surface,
    /// The key of the texture drawn (the terrain's colour map).
    pub base: Option<String>,
    /// The key of its bump map, if textures.json names one; its error map is
    /// the same key with "#". Only drawn when both can be read.
    pub bump: Option<String>,
    /// The ground: terrain and grnd_* textures, which have their own
    /// shininess.
    pub ground: bool,
}

impl MaterialPlan {
    /// How shiny the material is with these settings.
    pub fn shininess(&self, settings: ShininessSettings, blend: BlendMode) -> Shininess {
        Shininess::of(settings, self.ground, blend == BlendMode::Masked)
    }
}

/// What a converted material is drawn with. `GetMaterial` and
/// `MakeTerrainMaterial`; `terrain_detail_scale` is the player's Terrain
/// detail repeat.
pub fn plan(
    material: &MeshMaterial,
    textures: &TextureIndex,
    terrain_shaders: &TerrainShaders,
    terrain_detail_scale: f32,
) -> MaterialPlan {
    let base = texture_key(&material.textures);
    // Terrain: X-Ray blends four detail textures by the terrain mask.
    if let (Some(details), Some(base)) = (terrain_shaders.get(&material.shader), &base) {
        return MaterialPlan {
            surface: Surface::Terrain(Box::new(terrain(
                base,
                details,
                textures,
                terrain_detail_scale,
            ))),
            base: Some(base.clone()),
            bump: None,
            ground: true,
        };
    }
    let shader = material.shader.to_lowercase();
    let surface = match material.blend {
        BlendMode::Translucent => {
            let texture = material.textures.to_lowercase();
            let water = shader.contains("water") || texture.starts_with("textures/water/");
            let glass = shader.contains("glass")
                || shader.contains("window")
                || texture.contains("glass")
                || shader.contains("lens");
            let wallmark = shader.contains("wallmark") || (material.flags & MATERIAL_MODULATE != 0);
            if water {
                Surface::Water
            } else if glass {
                Surface::Glass
            } else if wallmark {
                Surface::Wallmark
            } else {
                Surface::Plain
            }
        }
        BlendMode::Masked
            if ["flora\\leaf", "flora/leaf", "trees\\", "trees/"]
                .iter()
                .any(|start| shader.starts_with(start)) =>
        {
            Surface::Foliage
        }
        _ => Surface::Plain,
    };
    let bump = base
        .as_deref()
        .and_then(|base| textures.bump(base))
        .filter(|bump| !bump.is_empty())
        .map(str::to_owned);
    MaterialPlan {
        surface,
        base,
        bump,
        ground: is_ground(material),
    }
}

/// The terrain of a base texture. `MakeTerrainMaterial`.
fn terrain(
    base: &str,
    details: &[String; 4],
    textures: &TextureIndex,
    terrain_detail_scale: f32,
) -> Terrain {
    // The base texture's name without "levels/<level>/" or "textures/".
    let relative = if let Some(rest) = base.strip_prefix("levels/") {
        rest.split_once('/').map_or(base, |(_, name)| name)
    } else {
        base.strip_prefix("textures/").unwrap_or(base)
    };
    let details = details
        .each_ref()
        .map(|detail| normalize_texture_path(detail));
    let detail_scale = textures
        .detail_scale(base)
        .or_else(|| textures.detail_scale(&format!("textures/{relative}")))
        .unwrap_or(64.0);
    Terrain {
        masks: [format!("{base}_mask"), format!("textures/{relative}_mask")],
        detail_bumps: details.each_ref().map(|detail| format!("{detail}_bump")),
        details,
        detail_scale: detail_scale * terrain_detail_scale,
    }
}

/// How much of the terrain's texture there is to a centimetre: it is mapped
/// straight down onto the terrain, so its scale comes from any three of its
/// vertices. `None` for a section without three vertices apart. In the
/// converter's space, as `ANoolithLevelActor` works it out for the terrain's
/// side projections.
pub fn terrain_uv_per_cm(mesh: &Mesh, section: &NmeshSection) -> Option<f32> {
    let first = section.first_index as usize;
    let end = (first + section.index_count as usize).min(mesh.indices.len());
    if end < first + 3 {
        return None;
    }
    let indices = &mesh.indices[first..end];
    let vertex = |index: u32| mesh.vertices.get(index as usize);
    let flat = |index: u32| vertex(index).map(|v| [v.position[0], v.position[1]]);
    let a = indices[0];
    let pa = flat(a)?;
    // The vertex farthest from the first, then the one farthest from the
    // line between them.
    let mut b = a;
    let mut far = 0.0f32;
    for &index in indices {
        let p = flat(index)?;
        let distance = (p[0] - pa[0]).powi(2) + (p[1] - pa[1]).powi(2);
        if distance > far {
            far = distance;
            b = index;
        }
    }
    let pb = flat(b)?;
    let ab = [pb[0] - pa[0], pb[1] - pa[1]];
    let mut c = a;
    let mut area = 0.0f32;
    for &index in indices {
        let p = flat(index)?;
        let cross = (ab[0] * (p[1] - pa[1]) - ab[1] * (p[0] - pa[0])).abs();
        if cross > area {
            area = cross;
            c = index;
        }
    }
    if area < 1.0 {
        return None;
    }
    // uv = M (x, y) + offset: M from the edges a->b and a->c.
    let pc = flat(c)?;
    let e2 = [pc[0] - pa[0], pc[1] - pa[1]];
    let uv = |index: u32| vertex(index).map(|v| v.uv0);
    let (ua, ub, uc) = (uv(a)?, uv(b)?, uv(c)?);
    let t1 = [ub[0] - ua[0], ub[1] - ua[1]];
    let t2 = [uc[0] - ua[0], uc[1] - ua[1]];
    let world = ab[0] * e2[1] - ab[1] * e2[0];
    let texture = t1[0] * t2[1] - t1[1] * t2[0];
    Some((texture / world).abs().sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::mesh::NmeshVertex;

    fn material(shader: &str, textures: &str, blend: BlendMode) -> MeshMaterial {
        MeshMaterial {
            shader: shader.to_owned(),
            textures: textures.to_owned(),
            blend,
            flags: 0,
        }
    }

    #[test]
    fn texture_keys_as_unreal_has_them() {
        assert_eq!(
            texture_key("Wood\\Wood_Board1,levels\\zaton\\lmap#1_1").as_deref(),
            Some("textures/wood/wood_board1")
        );
        assert_eq!(
            texture_key(",levels/l11_hospital/terrain/terrain_dry_gully_1.dds").as_deref(),
            Some("levels/l11_hospital/terrain/terrain_dry_gully_1")
        );
        assert_eq!(
            texture_key(" /textures/act/act_body.ntex").as_deref(),
            Some("textures/act/act_body")
        );
        assert_eq!(texture_key(""), None);
        assert_eq!(
            normalize_texture_path("detail\\detail_grnd_grass"),
            "textures/detail/detail_grnd_grass"
        );
        assert_eq!(
            normalize_texture_path("pfx\\pfx_a.bmp,pfx\\b"),
            "textures/pfx/pfx_a"
        );
    }

    #[test]
    fn the_texture_index_has_bumps_and_detail_scales() {
        let index = TextureIndex::parse(
            r#"{"format": "textures", "textures": {
                "textures/wood/board": {"bump": "textures/wood/board_bump", "detailScale": 5.5},
                "textures/grnd/earth": {"detailScale": 0},
                "textures/plain": {}
            }}"#,
        )
        .unwrap();
        assert_eq!(
            index.bump("textures/wood/board"),
            Some("textures/wood/board_bump")
        );
        assert_eq!(index.detail_scale("textures/wood/board"), Some(5.5));
        assert_eq!(index.detail_scale("textures/grnd/earth"), None);
        assert_eq!(index.bump("textures/plain"), None);
        assert!(TextureIndex::parse("{").is_none());
        assert_eq!(TextureIndex::parse("{}"), Some(TextureIndex::default()));
    }

    /// A blender as shaders.xr keeps it: the CLSID reversed, the name, then
    /// its properties.
    fn blender(name: &str, props: &[(&str, &str)]) -> Vec<u8> {
        let mut bytes = b" dloDmmB".to_vec();
        bytes.extend(name.as_bytes());
        bytes.push(0);
        bytes.extend([7u8; 16]);
        for (prop, value) in props {
            bytes.extend(prop.as_bytes());
            bytes.push(0);
            bytes.extend(value.as_bytes());
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn terrain_shaders_come_from_shaders_xr() {
        let mut bytes = vec![1u8; 40];
        bytes.extend(blender(
            "Terrain\\Terrain_Zaton",
            &[("R2-R", "detail\\zaton_grass"), ("R2-B", "$null")],
        ));
        bytes.extend(blender("terrain\\old", &[]));
        let shaders = TerrainShaders::parse(&bytes);
        assert_eq!(shaders.len(), 2);
        let zaton = shaders.get("terrain\\terrain_zaton").unwrap();
        assert_eq!(zaton[0], "detail\\zaton_grass");
        assert_eq!(zaton[1], DEFAULT_DETAILS[1]);
        assert_eq!(zaton[2], DEFAULT_DETAILS[2]);
        // The next blender's properties aren't this one's.
        assert_eq!(shaders.get("TERRAIN\\OLD").unwrap()[0], DEFAULT_DETAILS[0]);
        assert!(TerrainShaders::parse(b"no blenders").is_empty());
    }

    #[test]
    fn the_ground_has_its_own_shininess() {
        assert!(is_ground(&material(
            "default",
            "textures/grnd/grnd_earth",
            BlendMode::Opaque
        )));
        assert!(is_ground(&material("terrain\\x", "", BlendMode::Opaque)));
        assert!(!is_ground(&material(
            "default",
            "textures/wood/board",
            BlendMode::Opaque
        )));

        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        let matte = Shininess::of(ShininessSettings::default(), false, false);
        assert_eq!((matte.specular_glossy, matte.roughness_matte), (0.0, 1.0));
        let shiny = ShininessSettings {
            shininess: 1.0,
            ground_shininess: 0.5,
            matte: false,
        };
        let wall = Shininess::of(shiny, false, false);
        assert_eq!(
            [
                wall.specular_matte,
                wall.specular_glossy,
                wall.specular_no_bump
            ],
            [0.2, 0.5, 0.35]
        );
        assert_eq!((wall.roughness_matte, wall.roughness_glossy), (0.6, 0.4));
        assert!(near(
            Shininess::of(shiny, false, true).specular_no_bump,
            0.1
        ));
        let ground = Shininess::of(shiny, true, false);
        assert!(near(ground.specular_glossy, 0.25));
        assert!(near(ground.roughness_matte, 0.8) && near(ground.roughness_glossy, 0.7));
    }

    #[test]
    fn materials_get_their_base_material() {
        let index = TextureIndex::parse(
            r#"{"textures": {"textures/wood/board": {"bump": "textures/wood/board_bump"},
                "levels/zaton/terrain/terrain_zaton": {"detailScale": 32}}}"#,
        )
        .unwrap();
        let shaders = TerrainShaders::parse(&blender("terrain\\terrain_zaton", &[]));
        let plan_of = |shader: &str, textures: &str, blend| {
            plan(&material(shader, textures, blend), &index, &shaders, 2.0)
        };

        let board = plan_of(
            "default",
            "textures/wood/board,levels/zaton/lmap#1_1",
            BlendMode::Opaque,
        );
        assert_eq!(board.surface, Surface::Plain);
        assert_eq!(board.bump.as_deref(), Some("textures/wood/board_bump"));
        assert!(!board.ground);

        assert_eq!(
            plan_of(
                "effects\\water",
                "textures/water/water_ryaska",
                BlendMode::Translucent
            )
            .surface,
            Surface::Water
        );
        assert_eq!(
            plan_of("default", "textures/glass/glass_1", BlendMode::Translucent).surface,
            Surface::Glass
        );
        assert_eq!(
            plan_of("effects\\lens", "textures/x", BlendMode::Translucent).surface,
            Surface::Glass
        );
        assert_eq!(
            plan_of(
                "effects\\wallmarkblend",
                "textures/wm/wm_blood_1",
                BlendMode::Translucent
            )
            .surface,
            Surface::Wallmark
        );
        let mut modulated = material("default", "textures/wm/wm_scorch", BlendMode::Translucent);
        modulated.flags = MATERIAL_MODULATE;
        assert_eq!(
            plan(&modulated, &index, &shaders, 1.0).surface,
            Surface::Wallmark
        );
        assert_eq!(wallmark_style("wm\\wm_blood_2"), WallmarkStyle::Blood);
        assert_eq!(wallmark_style("wm\\wm_grenade"), WallmarkStyle::Scorch);
        assert_eq!(
            wallmark_style("wm\\wm_bullet_asfalt1"),
            WallmarkStyle::Alpha
        );
        assert!((wallmark_fade(10.0, 120.0, 15.0) - 1.0).abs() < 1e-6);
        assert!((wallmark_fade(112.5, 120.0, 15.0) - 0.5).abs() < 1e-6);
        assert_eq!(wallmark_fade(125.0, 120.0, 15.0), 0.0);
        assert_eq!(
            plan_of("default", "textures/water/x", BlendMode::Opaque).surface,
            Surface::Plain
        );
        assert_eq!(
            plan_of("flora\\leaf_wave", "textures/trees/leaf", BlendMode::Masked).surface,
            Surface::Foliage
        );
        assert_eq!(
            plan_of("trees\\trees", "textures/trees/leaf", BlendMode::Masked).surface,
            Surface::Foliage
        );
        assert_eq!(
            plan_of("flora\\leaf_wave", "textures/trees/leaf", BlendMode::Opaque).surface,
            Surface::Plain
        );

        let ground = plan_of(
            "Terrain\\Terrain_Zaton",
            "levels/zaton/terrain/terrain_zaton",
            BlendMode::Opaque,
        );
        assert!(ground.ground);
        let Surface::Terrain(terrain) = ground.surface else {
            panic!("not the terrain");
        };
        assert_eq!(
            terrain.masks,
            [
                "levels/zaton/terrain/terrain_zaton_mask",
                "textures/terrain/terrain_zaton_mask"
            ]
        );
        assert_eq!(terrain.details[3], "textures/detail/detail_grnd_yantar");
        assert_eq!(
            terrain.detail_bumps[0],
            "textures/detail/detail_grnd_grass_bump"
        );
        assert_eq!(terrain.detail_scale, 64.0);
        let ground = plan_of(
            "terrain\\terrain_zaton",
            "textures/terrain/terrain_zaton",
            BlendMode::Opaque,
        );
        let Surface::Terrain(terrain) = ground.surface else {
            panic!("not the terrain");
        };
        assert_eq!(terrain.detail_scale, 128.0);
    }

    #[test]
    fn the_terrains_texture_scale_comes_from_its_vertices() {
        // 40 m of ground with its texture once across it, and a vertex in the
        // middle.
        let vertex = |x: f32, y: f32| NmeshVertex {
            position: [x, y, 30.0],
            uv0: [x / 4000.0, y / 4000.0],
            ..NmeshVertex::default()
        };
        let mesh = Mesh {
            vertices: vec![
                vertex(0.0, 0.0),
                vertex(4000.0, 0.0),
                vertex(2000.0, 2000.0),
                vertex(0.0, 4000.0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            ..Mesh::default()
        };
        let all = NmeshSection {
            first_index: 0,
            index_count: 6,
            material_index: 0,
        };
        let per_cm = terrain_uv_per_cm(&mesh, &all).unwrap();
        assert!((per_cm - 1.0 / 4000.0).abs() < 1e-9);
        let short = NmeshSection {
            index_count: 2,
            ..all
        };
        assert_eq!(terrain_uv_per_cm(&mesh, &short), None);
    }
}
