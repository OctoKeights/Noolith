//! Noolith's base materials on Monorok's [`RuntimeMaterialDesc`]: port of
//! `NoolithMaterialBuilder.cpp` / `UNoolithAssetSubsystem::GetMaterial` (on
//! `unreal-last`) and `materials.rs` (on `bevy-last`).
//!
//! Maps [`Look`] (`Blend`, `LookKind::{Surface, Glass, Water, Wallmark, Terrain}`)
//! directly onto Monorok's multi-lobe Disney PBR + dielectric refraction +
//! RayQuery alpha-cutout material descriptor:
//! - opaque, alpha-tested (`alpha_cutoff = 0.5`), and translucent surfaces with
//!   reconstructed X-Ray tangent-space normal maps;
//! - foliage (`subsurface = 0.375` back-translucency + `alpha_cutoff = 0.5`);
//! - glass (`RuntimeMaterialDesc::dielectric_glass` at `IOR = 1.52`);
//! - swampy Zaton water (`RuntimeMaterialDesc::dielectric_glass` at `IOR = 1.33`
//!   with greenish-brown Beer-Lambert murk);
//! - static level wallmarks and dynamic bullet/scorch/blood decals.

use monorok::RuntimeMaterialDesc;
use noolith_game::materials::{Shininess, ShininessSettings, WallmarkStyle};

use crate::scene::{Blend, Look, LookKind};

/// Unreal's specular as perceptual reflectance (`sqrt(specular * 0.5)`).
#[must_use]
pub fn reflectance(specular: f32) -> f32 {
    (specular.max(0.0) * 0.5).sqrt()
}

/// Player material settings applied when building a level's [`RuntimeMaterialDesc`]s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawSettings {
    pub shininess: ShininessSettings,
    pub terrain_detail_scale: f32,
}

impl Default for DrawSettings {
    fn default() -> Self {
        Self {
            shininess: ShininessSettings::default(),
            terrain_detail_scale: 1.0,
        }
    }
}

/// Built Monorok material descriptor plus shadow-casting flag for a scene [`Look`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnLook {
    pub material: RuntimeMaterialDesc,
    pub cast_shadows: bool,
}

/// Converts a scene [`Look`] and registered texture IDs into a Monorok [`DrawnLook`].
#[must_use]
pub fn build_material(look: &Look, texture_ids: &[u32], settings: &DrawSettings) -> DrawnLook {
    let tex = |idx: Option<usize>| {
        idx.and_then(|i| texture_ids.get(i).copied())
            .filter(|&id| id != u32::MAX)
    };
    let albedo = tex(look.base);
    let shininess = Shininess::of(settings.shininess, look.ground, look.blend == Blend::Mask);

    match &look.kind {
        LookKind::Water => {
            let mut mat =
                RuntimeMaterialDesc::dielectric_glass([0.015, 0.035, 0.03], 1.33, 0.05, 0.45);
            mat.spectral_dispersion = 0.0;
            DrawnLook {
                material: mat,
                cast_shadows: false,
            }
        }
        LookKind::Glass => {
            let mut mat =
                RuntimeMaterialDesc::dielectric_glass([0.86, 0.91, 0.93], 1.52, 0.06, 0.35);
            mat.albedo_texture = albedo;
            mat.spectral_dispersion = 0.05;
            DrawnLook {
                material: mat,
                cast_shadows: false,
            }
        }
        LookKind::Wallmark => {
            let material = match look.blend {
                Blend::Opaque => RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.45, 0.45, 0.45, 1.0]
                    },
                    metallic: 0.0,
                    roughness: 0.94,
                    alpha_cutoff: 0.0,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                },
                Blend::Mask => RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.45, 0.45, 0.45, 1.0]
                    },
                    metallic: 0.0,
                    roughness: 0.94,
                    alpha_cutoff: 0.5,
                    albedo_texture: albedo,
                    ..RuntimeMaterialDesc::default()
                },
                Blend::Multiply => RuntimeMaterialDesc::decal_multiply(
                    albedo,
                    if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.45, 0.45, 0.45, 0.85]
                    },
                ),
                Blend::Alpha | Blend::Add => RuntimeMaterialDesc::decal_lit_alpha(
                    albedo,
                    if albedo.is_some() {
                        [1.0, 1.0, 1.0, 1.0]
                    } else {
                        [0.45, 0.45, 0.45, 0.85]
                    },
                    0.94,
                ),
            };
            DrawnLook {
                material,
                cast_shadows: false,
            }
        }
        LookKind::Surface {
            bump_normal,
            foliage,
        } => {
            let rough = shininess.roughness_matte.clamp(0.78, 0.94);
            match look.blend {
                Blend::Multiply => DrawnLook {
                    material: RuntimeMaterialDesc::decal_multiply(
                        albedo,
                        if albedo.is_some() {
                            [1.0, 1.0, 1.0, 1.0]
                        } else {
                            [0.46, 0.45, 0.43, 0.85]
                        },
                    ),
                    cast_shadows: false,
                },
                Blend::Alpha | Blend::Add => {
                    let mut mat = RuntimeMaterialDesc::decal_lit_alpha(
                        albedo,
                        if albedo.is_some() {
                            [1.0, 1.0, 1.0, 1.0]
                        } else {
                            [0.46, 0.45, 0.43, 0.65]
                        },
                        rough,
                    );
                    mat.normal_texture = tex(*bump_normal);
                    DrawnLook {
                        material: mat,
                        cast_shadows: false,
                    }
                }
                Blend::Opaque | Blend::Mask => {
                    let cutoff = if look.blend == Blend::Mask { 0.5 } else { 0.0 };
                    DrawnLook {
                        material: RuntimeMaterialDesc {
                            base_color: if albedo.is_some() {
                                [1.0, 1.0, 1.0, 1.0]
                            } else if *foliage || look.blend == Blend::Mask {
                                [0.18, 0.21, 0.14, 1.0]
                            } else {
                                [0.46, 0.45, 0.43, 1.0]
                            },
                            metallic: 0.0,
                            roughness: rough,
                            alpha_cutoff: cutoff,
                            subsurface: if *foliage { 0.375 } else { 0.0 },
                            albedo_texture: albedo,
                            normal_texture: tex(*bump_normal),
                            ..RuntimeMaterialDesc::default()
                        },
                        cast_shadows: look.traced(),
                    }
                }
            }
        }
        LookKind::Terrain(terrain) => {
            let mask_tex = tex(terrain.mask);
            let detail_tex = terrain.details.map(tex);
            let has_splat = mask_tex.is_some() && detail_tex.iter().any(Option::is_some);
            DrawnLook {
                material: RuntimeMaterialDesc {
                    base_color: if albedo.is_some() {
                        if has_splat {
                            [1.0, 1.0, 1.0, 1.0]
                        } else {
                            [0.68, 0.68, 0.64, 1.0]
                        }
                    } else {
                        [0.42, 0.40, 0.34, 1.0]
                    },
                    metallic: 0.0,
                    roughness: shininess.roughness_matte.clamp(0.84, 0.95),
                    albedo_texture: albedo,
                    splat_mask_texture: mask_tex,
                    splat_detail_textures: detail_tex,
                    splat_detail_scale: (terrain.detail_scale * settings.terrain_detail_scale)
                        .max(1.0),
                    splat_uv_per_metre: terrain.uv_per_metre.max(0.0),
                    ..RuntimeMaterialDesc::default()
                },
                cast_shadows: true,
            }
        }
    }
}

/// Builds a Monorok [`RuntimeMaterialDesc`] for dynamic bullet holes, scorch
/// marks, and blood splatters (`bullets.rs` / `physics.rs`).
#[must_use]
pub fn dynamic_wallmark_material(
    albedo_texture: Option<u32>,
    style: WallmarkStyle,
) -> RuntimeMaterialDesc {
    match style {
        WallmarkStyle::Scorch => RuntimeMaterialDesc::decal_multiply(
            albedo_texture,
            if albedo_texture.is_some() {
                [1.0, 1.0, 1.0, 0.92]
            } else {
                [0.22, 0.20, 0.18, 0.88]
            },
        ),
        WallmarkStyle::Blood => {
            let mut mat = RuntimeMaterialDesc::decal_lit_alpha(
                albedo_texture,
                if albedo_texture.is_some() {
                    [0.82, 0.14, 0.12, 0.94]
                } else {
                    [0.52, 0.06, 0.05, 0.90]
                },
                0.20,
            );
            mat.clearcoat = 0.55;
            mat.clearcoat_roughness = 0.16;
            mat
        }
        WallmarkStyle::Alpha => {
            RuntimeMaterialDesc::decal_lit_alpha(albedo_texture, [1.0, 1.0, 1.0, 0.92], 0.94)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unreals_specular_is_reflectance() {
        assert!((reflectance(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(reflectance(0.0), 0.0);
        assert_eq!(reflectance(-1.0), 0.0);
    }

    #[test]
    fn water_glass_and_foliage_map_to_monorok_optical_lobes() {
        let settings = DrawSettings::default();
        let tex = [10u32, 20u32];

        let water = build_material(
            &Look {
                blend: Blend::Alpha,
                base: Some(0),
                kind: LookKind::Water,
                ground: false,
            },
            &tex,
            &settings,
        );
        assert!(!water.cast_shadows);
        assert!((water.material.ior - 1.33).abs() < 1e-5);
        assert!(water.material.base_color[3] < 0.95);

        let foliage = build_material(
            &Look {
                blend: Blend::Mask,
                base: Some(0),
                kind: LookKind::Surface {
                    bump_normal: Some(1),
                    foliage: true,
                },
                ground: false,
            },
            &tex,
            &settings,
        );
        assert!(foliage.cast_shadows);
        assert_eq!(foliage.material.alpha_cutoff, 0.5);
        assert!((foliage.material.subsurface - 0.375).abs() < 1e-5);
        assert_eq!(foliage.material.albedo_texture, Some(10));
        assert_eq!(foliage.material.normal_texture, Some(20));

        let splat_tex = [5u32, 6, 11, 12, 13, 14];
        let terrain = build_material(
            &Look {
                blend: Blend::Opaque,
                base: Some(0),
                kind: LookKind::Terrain(crate::scene::TerrainLook {
                    mask: Some(1),
                    details: [Some(2), Some(3), Some(4), Some(5)],
                    detail_scale: 60.0,
                    uv_per_metre: 0.002,
                }),
                ground: true,
            },
            &splat_tex,
            &DrawSettings {
                terrain_detail_scale: 1.5,
                ..settings
            },
        );
        assert!(terrain.cast_shadows);
        assert_eq!(terrain.material.base_color, [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(terrain.material.albedo_texture, Some(5));
        assert_eq!(terrain.material.splat_mask_texture, Some(6));
        assert_eq!(
            terrain.material.splat_detail_textures,
            [Some(11), Some(12), Some(13), Some(14)]
        );
        assert!((terrain.material.splat_detail_scale - 90.0).abs() < 1e-4);
        assert!((terrain.material.splat_uv_per_metre - 0.002).abs() < 1e-6);
    }

    #[test]
    fn dynamic_wallmarks_configure_scorch_blood_and_alpha() {
        let sc = dynamic_wallmark_material(Some(3), WallmarkStyle::Scorch);
        assert!(sc.roughness > 0.9);
        assert_eq!(sc.albedo_texture, Some(3));

        let blood = dynamic_wallmark_material(Some(4), WallmarkStyle::Blood);
        assert!(blood.roughness < 0.5);
        assert!(blood.clearcoat > 0.0);
    }
}
