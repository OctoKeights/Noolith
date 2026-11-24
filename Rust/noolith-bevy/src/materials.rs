//! Noolith's base materials in Bevy: the port of the base materials Unreal
//! made in the editor (NoolithMaterialBuilder.cpp) and of how
//! `UNoolithAssetSubsystem::GetMaterial` filled them in
//! (NoolithAssetSubsystem.cpp), on the `unreal-last` branch. Which material a
//! surface gets is decided in `noolith_game::materials`; the scene's
//! [`Look`]s carry the choice, and here they become Bevy's materials:
//!
//! - opaque, alpha-tested and see-through surfaces: a `StandardMaterial`, or
//!   with X-Ray's bump maps a [`SurfaceMaterial`] (shaders/surface.wesl);
//! - leaves: alpha-tested, letting the light through from behind (Unreal's
//!   two-sided foliage, Bevy's diffuse transmission);
//! - glass: a [`SurfaceMaterial`] whose coverage grows at a grazing angle;
//! - water: a [`WaterMaterial`] (shaders/water.wesl), with waves, showing
//!   what's under it;
//! - the terrain: a [`TerrainMaterial`] (shaders/terrain.wesl).
//!
//! Solari traces rays against `StandardMaterial`s only, so a surface drawn
//! with one of Noolith's shaders is traced as a `StandardMaterial` of its
//! colour ([`Drawn::traced`]).

use bevy::asset::{AssetPath, embedded_asset, embedded_path};
use bevy::ecs::system::SystemParam;
use bevy::material::OpaqueRendererMethod;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Face, ShaderType};
use bevy::shader::ShaderRef;
use noolith_game::materials::{Shininess, ShininessSettings, WallmarkStyle};

use crate::scene::{Blend, Look, LookKind, TerrainLook};

/// A surface with X-Ray's bump maps, or glass.
pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;
/// X-Ray's terrain.
pub type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainLayers>;
/// X-Ray's water.
pub type WaterMaterial = ExtendedMaterial<StandardMaterial, Water>;
/// X-Ray's static level wallmarks and dynamic bullet, scorch, and blood decals.
pub type WallmarkMaterial = ExtendedMaterial<StandardMaterial, WallmarkExt>;

/// `Surface::uniform`'s flags.
const USE_BUMP: u32 = 1;
const GLASS: u32 = 2;

/// What shaders/surface.wesl reads of a surface.
#[derive(Clone, Copy, Debug, Default, ShaderType, Reflect)]
pub struct SurfaceUniform {
    pub specular_matte: f32,
    pub specular_glossy: f32,
    pub specular_no_bump: f32,
    pub roughness_matte: f32,
    pub roughness_glossy: f32,
    pub flags: u32,
    pub glass_opacity: f32,
    pub unused: f32,
}

/// M_NoolithOpaque, M_NoolithMasked, M_NoolithTranslucent and
/// M_NoolithFoliage with a bump map, and M_NoolithGlass.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Surface {
    #[uniform(100)]
    pub uniform: SurfaceUniform,
    /// X-Ray's `*_bump`.
    #[texture(101)]
    #[sampler(102)]
    pub bump: Option<Handle<Image>>,
    /// X-Ray's `*_bump#`.
    #[texture(103)]
    #[sampler(104)]
    pub bump_error: Option<Handle<Image>>,
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/surface.wesl"))
    }

    fn deferred_fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/surface.wesl"))
    }
}

/// What shaders/terrain.wesl reads of the terrain.
#[derive(Clone, Copy, Debug, Default, ShaderType, Reflect)]
pub struct TerrainUniform {
    pub detail_scale: f32,
    pub uv_per_metre: f32,
    pub roughness: f32,
    pub specular: f32,
    pub use_detail_bump: u32,
    pub unused_1: u32,
    pub unused_2: u32,
    pub unused_3: u32,
}

/// M_NoolithTerrain: the mask, and the details of its four channels with
/// their bump maps. The base colour map is the `StandardMaterial`'s.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct TerrainLayers {
    #[uniform(100)]
    pub uniform: TerrainUniform,
    #[texture(101)]
    #[sampler(102)]
    pub mask: Option<Handle<Image>>,
    #[texture(103)]
    pub detail_r: Option<Handle<Image>>,
    #[texture(104)]
    pub detail_g: Option<Handle<Image>>,
    #[texture(105)]
    pub detail_b: Option<Handle<Image>>,
    #[texture(106)]
    pub detail_a: Option<Handle<Image>>,
    #[texture(107)]
    pub detail_bump_r: Option<Handle<Image>>,
    #[texture(108)]
    pub detail_bump_g: Option<Handle<Image>>,
    #[texture(109)]
    pub detail_bump_b: Option<Handle<Image>>,
    #[texture(110)]
    pub detail_bump_a: Option<Handle<Image>>,
}

impl MaterialExtension for TerrainLayers {
    fn fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/terrain.wesl"))
    }

    fn deferred_fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/terrain.wesl"))
    }
}

/// What shaders/water.wesl reads of the water.
#[derive(Clone, Copy, Debug, ShaderType, Reflect)]
pub struct WaterUniform {
    /// The waves' height (1 = Unreal's).
    pub ripples: f32,
    pub wave_speed: f32,
    pub unused_1: f32,
    pub unused_2: f32,
}

impl Default for WaterUniform {
    fn default() -> Self {
        WaterUniform {
            ripples: 1.0,
            wave_speed: 0.5,
            unused_1: 0.0,
            unused_2: 0.0,
        }
    }
}

/// M_NoolithWater. See-through, so it is only ever drawn forward.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct Water {
    #[uniform(100)]
    pub uniform: WaterUniform,
}

impl MaterialExtension for Water {
    fn fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/water.wesl"))
    }
}

/// `WallmarkUniform::flags` bits read by `shaders/wallmark.wesl`.
pub const WALLMARK_MULTIPLY: u32 = 1;
pub const WALLMARK_DYNAMIC: u32 = 4;

/// Uniform parameters for `shaders/wallmark.wesl`.
#[derive(Clone, Copy, Debug, Default, ShaderType, Reflect)]
pub struct WallmarkUniform {
    pub spawn_time: f32,
    pub ttl: f32,
    pub fade_duration: f32,
    pub flags: u32,
}

/// Extension material for static level wallmarks and runtime surface decals.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct WallmarkExt {
    #[uniform(100)]
    pub uniform: WallmarkUniform,
}

impl MaterialExtension for WallmarkExt {
    fn fragment_shader() -> ShaderRef {
        shader(embedded_path!("shaders/wallmark.wesl"))
    }
}

/// Builds a [`WallmarkMaterial`] for a dynamic bullet hole, blast scorch, blood
/// splatter, or impact scuff spawned at `spawn_time`.
pub fn dynamic_wallmark_material(
    image: Handle<Image>,
    style: WallmarkStyle,
    spawn_time: f32,
    ttl: f32,
    fade_duration: f32,
) -> WallmarkMaterial {
    let multiply = style == WallmarkStyle::Scorch;
    let roughness = match style {
        WallmarkStyle::Blood => 0.42,
        WallmarkStyle::Alpha | WallmarkStyle::Scorch => 0.96,
    };
    let reflectance_val = match style {
        WallmarkStyle::Blood => reflectance(0.35),
        WallmarkStyle::Alpha | WallmarkStyle::Scorch => 0.0,
    };
    WallmarkMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(image),
            alpha_mode: if multiply {
                AlphaMode::Multiply
            } else {
                AlphaMode::Blend
            },
            perceptual_roughness: roughness,
            reflectance: reflectance_val,
            cull_mode: None,
            double_sided: true,
            depth_bias: 24.0,
            ..default()
        },
        extension: WallmarkExt {
            uniform: WallmarkUniform {
                spawn_time,
                ttl,
                fade_duration,
                flags: WALLMARK_DYNAMIC | if multiply { WALLMARK_MULTIPLY } else { 0 },
            },
        },
    }
}

fn shader(path: std::path::PathBuf) -> ShaderRef {
    ShaderRef::Path(AssetPath::from_path_buf(path).with_source("embedded"))
}

pub struct MaterialsPlugin;

impl Plugin for MaterialsPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/surface.wesl");
        embedded_asset!(app, "shaders/terrain.wesl");
        embedded_asset!(app, "shaders/water.wesl");
        embedded_asset!(app, "shaders/wallmark.wesl");
        app.add_plugins((
            MaterialPlugin::<SurfaceMaterial>::default(),
            MaterialPlugin::<TerrainMaterial>::default(),
            MaterialPlugin::<WaterMaterial>::default(),
            MaterialPlugin::<WallmarkMaterial>::default(),
        ));
    }
}

/// Unreal's specular as Bevy's reflectance: Unreal's F0 is 0.08 x specular,
/// Bevy's 0.16 x reflectance squared.
pub fn reflectance(specular: f32) -> f32 {
    (specular.max(0.0) * 0.5).sqrt()
}

/// The material assets a look can become.
#[derive(SystemParam)]
pub struct MaterialAssets<'w> {
    pub standard: ResMut<'w, Assets<StandardMaterial>>,
    surface: ResMut<'w, Assets<SurfaceMaterial>>,
    terrain: ResMut<'w, Assets<TerrainMaterial>>,
    water: ResMut<'w, Assets<WaterMaterial>>,
    wallmark: ResMut<'w, Assets<WallmarkMaterial>>,
}

/// What the looks are drawn with: how the level is lit, and the player's
/// settings for its materials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawSettings {
    /// Bevy's own lighting (else Solari's).
    pub raster: bool,
    pub shininess: ShininessSettings,
    /// The player's Terrain detail repeat.
    pub terrain_detail_scale: f32,
}

/// How opaque surfaces are drawn: forward under Bevy's own lighting, into
/// the deferred buffers under Solari (which lights them from there).
pub fn render_method(raster: bool) -> OpaqueRendererMethod {
    if raster {
        OpaqueRendererMethod::Forward
    } else {
        OpaqueRendererMethod::Deferred
    }
}

/// What a piece is drawn with.
#[derive(Clone, Debug)]
pub enum Raster {
    Standard(Handle<StandardMaterial>),
    Surface(Handle<SurfaceMaterial>),
    Terrain(Handle<TerrainMaterial>),
    Water(Handle<WaterMaterial>),
    Wallmark(Handle<WallmarkMaterial>),
}

impl Raster {
    /// Inserts the matching `MeshMaterial3d` component on `entity`.
    pub fn insert_into(&self, entity: &mut EntityCommands) {
        match self {
            Raster::Standard(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Surface(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Terrain(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Water(material) => entity.insert(MeshMaterial3d(material.clone())),
            Raster::Wallmark(material) => entity.insert(MeshMaterial3d(material.clone())),
        };
    }
}

/// A look as Bevy's materials.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub raster: Raster,
    /// What Solari traces rays against, for a piece it can: the same
    /// material when it is a `StandardMaterial`, or one of its colour.
    pub traced: Option<Handle<StandardMaterial>>,
    /// Water casts no shadow (an opaque surface would shade what's under it).
    pub casts_shadows: bool,
}

impl Drawn {
    /// Whether Solari traces the piece's own material, so the piece itself
    /// can be in its scene.
    pub fn traces_itself(&self) -> bool {
        matches!((&self.raster, &self.traced), (Raster::Standard(drawn), Some(traced)) if drawn == traced)
    }
}

/// The look as Bevy's materials, with the scene's images as handles. Bevy's
/// ordinary lighting can let light through leaves; Solari's can't (its
/// lighting is deferred, and the deferred buffers don't keep it).
pub fn draw(
    look: &Look,
    images: &[Handle<Image>],
    settings: &DrawSettings,
    assets: &mut MaterialAssets,
) -> Drawn {
    let image = |index: Option<usize>| index.and_then(|index| images.get(index)).cloned();
    let shininess = Shininess::of(settings.shininess, look.ground, look.blend == Blend::Mask);
    let base = standard(look, image(look.base), shininess, settings.raster);
    let traced = look.traced().then(|| assets.standard.add(base.clone()));
    let raster = settings.raster;
    let (drawn, casts_shadows) = match &look.kind {
        LookKind::Surface {
            bump: None,
            foliage,
        } => {
            let mut material = base;
            if *foliage {
                foliage_light(&mut material, raster);
            }
            let handle = match &traced {
                Some(traced) if !*foliage => traced.clone(),
                _ => assets.standard.add(material),
            };
            (Raster::Standard(handle), true)
        }
        LookKind::Surface {
            bump: Some((bump, error)),
            foliage,
        } => {
            let mut material = base;
            if *foliage {
                foliage_light(&mut material, raster);
            }
            let surface = Surface {
                uniform: surface_uniform(shininess, USE_BUMP),
                bump: image(Some(*bump)),
                bump_error: image(Some(*error)),
            };
            let handle = assets.surface.add(SurfaceMaterial {
                base: material,
                extension: surface,
            });
            (Raster::Surface(handle), true)
        }
        LookKind::Glass => {
            // Windows, bottles, lenses: sharp reflections, seen and lit from
            // both sides alike.
            let material = StandardMaterial {
                perceptual_roughness: 0.05,
                reflectance: reflectance(1.0),
                double_sided: true,
                cull_mode: None,
                ..base
            };
            let mut uniform = surface_uniform(shininess, GLASS);
            uniform.glass_opacity = 1.0;
            let handle = assets.surface.add(SurfaceMaterial {
                base: material,
                extension: Surface {
                    uniform,
                    ..default()
                },
            });
            (Raster::Surface(handle), true)
        }
        LookKind::Water => {
            let handle = assets.water.add(WaterMaterial {
                base: water(),
                extension: Water::default(),
            });
            (Raster::Water(handle), false)
        }
        LookKind::Wallmark => {
            let multiply = look.blend == Blend::Multiply;
            let material = StandardMaterial {
                perceptual_roughness: 0.95,
                reflectance: 0.0,
                double_sided: true,
                cull_mode: None,
                depth_bias: 24.0,
                ..base
            };
            let handle = assets.wallmark.add(WallmarkMaterial {
                base: material,
                extension: WallmarkExt {
                    uniform: WallmarkUniform {
                        flags: if multiply { WALLMARK_MULTIPLY } else { 0 },
                        ..default()
                    },
                },
            });
            (Raster::Wallmark(handle), false)
        }
        LookKind::Terrain(terrain) => {
            let layers = terrain_layers(terrain, shininess, settings.terrain_detail_scale, &image);
            let handle = assets.terrain.add(TerrainMaterial {
                base,
                extension: layers,
            });
            (Raster::Terrain(handle), true)
        }
    };
    Drawn {
        raster: drawn,
        traced,
        casts_shadows,
    }
}

/// The base colour, blend and shininess of a look, as the base materials
/// have them without a bump map.
fn standard(
    look: &Look,
    texture: Option<Handle<Image>>,
    shininess: Shininess,
    raster: bool,
) -> StandardMaterial {
    let see_through = matches!(look.blend, Blend::Alpha | Blend::Add | Blend::Multiply);
    StandardMaterial {
        // Unreal's default colour, where the texture is missing.
        base_color: if texture.is_some() {
            Color::WHITE
        } else {
            Color::srgb_u8(128, 128, 128)
        },
        base_color_texture: texture,
        perceptual_roughness: shininess.roughness_matte,
        reflectance: reflectance(shininess.specular_no_bump),
        opaque_render_method: render_method(raster),
        alpha_mode: match look.blend {
            Blend::Opaque => AlphaMode::Opaque,
            Blend::Mask => AlphaMode::Mask(0.5),
            Blend::Alpha => AlphaMode::Blend,
            Blend::Add => AlphaMode::Add,
            Blend::Multiply => AlphaMode::Multiply,
        },
        // X-Ray draws every surface one-sided: the two-sided ones (leaves,
        // fences, girders) were given a mirrored copy of each face. Drawing
        // those from both sides too puts two faces in one place, which flicker.
        // See-through ones are drawn from both sides, and lit alike on both
        // (their normal isn't turned round).
        double_sided: false,
        cull_mode: if see_through { None } else { Some(Face::Back) },
        ..default()
    }
}

/// Leaves let some of the light through from behind: Unreal gave what comes
/// through 0.6 of the leaf's colour. Bevy takes the light through from the
/// light on the front, so 0.375 of it through keeps the same share between
/// the two sides. Under Solari, leaves stay deferred, without it.
fn foliage_light(material: &mut StandardMaterial, raster: bool) {
    if raster {
        material.diffuse_transmission = 0.375;
    }
}

fn surface_uniform(shininess: Shininess, flags: u32) -> SurfaceUniform {
    SurfaceUniform {
        specular_matte: shininess.specular_matte,
        specular_glossy: shininess.specular_glossy,
        specular_no_bump: shininess.specular_no_bump,
        roughness_matte: shininess.roughness_matte,
        roughness_glossy: shininess.roughness_glossy,
        flags,
        glass_opacity: 1.0,
        unused: 0.0,
    }
}

/// Unreal's single layer water as Bevy's transmission: like real water it
/// reflects about 2% looking straight down and nearly everything at a grazing
/// angle (Unreal's specular 0.255), smooth (roughness 0.04), and lets through
/// what's behind it, coloured by Zaton's swampy rivers' absorption (0.45, 0.16
/// and 0.3 a metre: red goes first, then blue; a greenish-brown murk) over a
/// depth of 1.5 m. Unreal's absorption was by the real depth of the water.
fn water() -> StandardMaterial {
    let absorption = Vec3::new(0.45, 0.16, 0.3);
    let through = (-absorption).exp();
    StandardMaterial {
        base_color: Color::linear_rgb(0.015, 0.035, 0.03),
        perceptual_roughness: 0.04,
        reflectance: reflectance(0.255),
        specular_transmission: 1.0,
        thickness: 1.5,
        ior: 1.33,
        attenuation_distance: 1.0,
        attenuation_color: Color::linear_rgb(through.x, through.y, through.z),
        double_sided: false,
        cull_mode: None,
        ..default()
    }
}

fn terrain_layers(
    terrain: &TerrainLook,
    shininess: Shininess,
    detail_repeat: f32,
    image: &impl Fn(Option<usize>) -> Option<Handle<Image>>,
) -> TerrainLayers {
    let [detail_r, detail_g, detail_b, detail_a] = terrain.details.map(image);
    let bumps = terrain
        .detail_bumps
        .map(|bumps| bumps.map(|bump| image(Some(bump))));
    let [detail_bump_r, detail_bump_g, detail_bump_b, detail_bump_a] =
        bumps.clone().unwrap_or_default();
    TerrainLayers {
        uniform: TerrainUniform {
            detail_scale: terrain.detail_scale * detail_repeat,
            uv_per_metre: terrain.uv_per_metre,
            roughness: shininess.roughness_matte,
            specular: shininess.specular_no_bump,
            use_detail_bump: u32::from(bumps.is_some()),
            ..default()
        },
        mask: image(terrain.mask),
        detail_r,
        detail_g,
        detail_b,
        detail_a,
        detail_bump_r,
        detail_bump_g,
        detail_bump_b,
        detail_bump_a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreals_specular_is_bevys_reflectance() {
        // Both are 4% at their defaults, and nothing at 0.
        assert!((reflectance(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(reflectance(0.0), 0.0);
        assert_eq!(reflectance(-1.0), 0.0);
    }

    #[test]
    fn dynamic_wallmarks_configure_alpha_scorch_and_blood_modes() {
        let sc =
            dynamic_wallmark_material(Handle::default(), WallmarkStyle::Scorch, 12.0, 120.0, 15.0);
        assert_eq!(sc.base.alpha_mode, AlphaMode::Multiply);
        assert_eq!(sc.base.depth_bias, 24.0);
        assert_eq!(
            sc.extension.uniform.flags,
            WALLMARK_DYNAMIC | WALLMARK_MULTIPLY
        );
        assert_eq!(sc.extension.uniform.spawn_time, 12.0);
        assert_eq!(sc.extension.uniform.ttl, 120.0);

        let blood =
            dynamic_wallmark_material(Handle::default(), WallmarkStyle::Blood, 5.0, 120.0, 15.0);
        assert_eq!(blood.base.alpha_mode, AlphaMode::Blend);
        assert!(blood.base.perceptual_roughness < 0.5);
        assert!(blood.base.reflectance > 0.0);
        assert_eq!(blood.extension.uniform.flags, WALLMARK_DYNAMIC);

        let bullet =
            dynamic_wallmark_material(Handle::default(), WallmarkStyle::Alpha, 0.0, 120.0, 15.0);
        assert_eq!(bullet.base.alpha_mode, AlphaMode::Blend);
        assert!(bullet.base.perceptual_roughness > 0.9);
        assert_eq!(bullet.base.reflectance, 0.0);
    }
}
