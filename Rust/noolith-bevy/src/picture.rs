//! The picture's finish over the level, by the settings: bloom round what is
//! bright, sharpening, saturation and contrast. Nothing of Unreal's: these
//! are the effects a post-processing injector such as ReShade gives a game,
//! as settings.
//!
//! Bloom is Bevy's, its natural look scaled by the Bloom setting (X-Ray's
//! own renderer blooms too; 0 turns it off). Sharpening is AMD's contrast
//! adaptive sharpening, after the tone mapping, which takes back some of
//! what DLSS's Ray Reconstruction or the temporal anti-aliasing soften
//! (0 turns it off). Saturation is Bevy's colour grading, the same over the
//! shadows, midtones and highlights. Contrast is a pass of its own over the
//! tone-mapped picture (`shaders/contrast.wesl`), about the screen's middle
//! grey: Bevy's grading takes contrast about 0.5 of the light before it is
//! tone mapped, far above most of a level's, and even 1.1 crushed Zaton's
//! shadows to black. A Saturation or Contrast of 1 leaves the picture as it
//! is.

use bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening;
use bevy::asset::embedded_asset;
use bevy::core_pipeline::Core3dSystems;
use bevy::core_pipeline::fullscreen_material::{FullscreenMaterial, FullscreenMaterialPlugin};
use bevy::core_pipeline::tonemapping::tonemapping;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::BoxedSystem;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::extract_component::ExtractComponent;
use bevy::render::render_resource::ShaderType;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::shader::ShaderRef;

use crate::AppState;
use crate::level::LevelPart;
use crate::shell::Shell;

/// The Contrast setting over the tone-mapped picture, as the shader has it.
#[derive(Component, ExtractComponent, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
#[extract_app(RenderApp)]
pub struct Contrast {
    amount: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

impl FullscreenMaterial for Contrast {
    fn fragment_shader() -> ShaderRef {
        "embedded://noolith_bevy/shaders/contrast.wesl".into()
    }

    /// Over the tone-mapped picture, as the screen shows it.
    fn schedule_configs(system: ScheduleConfigs<BoxedSystem>) -> ScheduleConfigs<BoxedSystem> {
        system.in_set(Core3dSystems::PostProcess).after(tonemapping)
    }
}

pub struct PicturePlugin;

impl Plugin for PicturePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/contrast.wesl");
        app.add_plugins(FullscreenMaterialPlugin::<Contrast>::default())
            .add_systems(Update, finish.run_if(in_state(AppState::Playing)));
    }
}

/// The finish the settings ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Finish {
    bloom: f32,
    sharpening: f32,
    saturation: f32,
    contrast: f32,
}

impl Finish {
    fn of(shell: &Shell) -> Finish {
        let get = |name| shell.settings.get(name);
        Finish {
            bloom: get("noolith.Bloom"),
            sharpening: get("noolith.Sharpening"),
            saturation: get("noolith.Saturation"),
            contrast: get("noolith.Contrast"),
        }
    }

    fn bloom(&self) -> Option<Bloom> {
        (self.bloom > 0.0).then_some(Bloom {
            intensity: self.bloom,
            ..Bloom::NATURAL
        })
    }

    fn sharpening(&self) -> Option<ContrastAdaptiveSharpening> {
        (self.sharpening > 0.0).then_some(ContrastAdaptiveSharpening {
            enabled: true,
            sharpening_strength: self.sharpening.min(1.0),
            denoise: false,
        })
    }

    fn grading(&self) -> ColorGrading {
        ColorGrading::with_identical_sections(
            ColorGradingGlobal::default(),
            ColorGradingSection {
                saturation: self.saturation,
                ..default()
            },
        )
    }

    fn contrast(&self) -> Option<Contrast> {
        ((self.contrast - 1.0).abs() > 1e-3).then_some(Contrast {
            amount: self.contrast,
            ..Contrast::default()
        })
    }
}

/// Gives the level's camera the finish the settings ask for, when they
/// change or a level is entered.
fn finish(
    mut commands: Commands,
    shell: Res<Shell>,
    cameras: Query<Entity, (With<Camera3d>, With<LevelPart>)>,
    mut done: Local<Option<(Entity, Finish)>>,
) {
    let Ok(camera) = cameras.single() else {
        return;
    };
    let wanted = Finish::of(&shell);
    if *done == Some((camera, wanted)) {
        return;
    }
    *done = Some((camera, wanted));
    let mut camera = commands.entity(camera);
    camera.insert(wanted.grading());
    match wanted.bloom() {
        Some(bloom) => camera.insert(bloom),
        None => camera.remove::<Bloom>(),
    };
    match wanted.sharpening() {
        Some(sharpening) => camera.insert(sharpening),
        None => camera.remove::<ContrastAdaptiveSharpening>(),
    };
    match wanted.contrast() {
        Some(contrast) => camera.insert(contrast),
        None => camera.remove::<Contrast>(),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_asked_for_leaves_the_picture_be() {
        let finish = Finish {
            bloom: 0.0,
            sharpening: 0.0,
            saturation: 1.0,
            contrast: 1.0,
        };
        assert!(finish.bloom().is_none());
        assert!(finish.sharpening().is_none());
        assert!(finish.contrast().is_none());
        assert_eq!(finish.grading(), ColorGrading::default());
    }

    #[test]
    fn the_settings_set_the_effects() {
        let finish = Finish {
            bloom: 0.2,
            sharpening: 0.5,
            saturation: 1.3,
            contrast: 0.8,
        };
        assert_eq!(finish.bloom().map(|bloom| bloom.intensity), Some(0.2));
        assert_eq!(
            finish
                .sharpening()
                .map(|sharpening| sharpening.sharpening_strength),
            Some(0.5)
        );
        assert_eq!(finish.contrast().map(|contrast| contrast.amount), Some(0.8));
        let grading = finish.grading();
        assert!(
            grading
                .all_sections()
                .all(|section| section.saturation == 1.3)
        );
    }
}
