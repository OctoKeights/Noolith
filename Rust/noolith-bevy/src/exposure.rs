//! Unreal's eye adaptation: the port of the exposure Noolith had Unreal
//! give the level. That was Unreal's own auto exposure, its luminance range
//! extended (Config/DefaultEngine.ini on the `unreal-last` branch), with the
//! bias of `noolith.Exposure` (NoolithEnvironment.cpp).
//!
//! Bevy's auto exposure works as Unreal's does, and is set as Unreal's
//! defaults were: a histogram of the view's light leaving out its darkest and
//! brightest 10%, adapting at 3 stops a second to brighter scenes and 1 to
//! darker ones, slowing over the last 1.5. The histogram reaches 8 stops
//! either side of the light the camera's fixed exposure makes 1: down to the
//! dimmest light Unreal's histogram took (2^-8 cd/m²), which nights near.
//!
//! Where it brings the average light is set from X-Ray's own brightness. Unreal
//! brought it to 18% grey, then half a stop below (noolith.Exposure's
//! default), under a sky dome pi / 10 as bright as this one. Here that made
//! an afternoon on the test level look like dusk, its grass and sky over two
//! stops darker than X-Ray draws them. So the average goes to 0.6 (about 1.7
//! stops above 18% grey), which brings them to about 55% and 70% grey on
//! screen, as on X-Ray's. On the games' own levels that was too bright, so
//! they're drawn at half that (Sam's call, 20 November 2026): the average
//! goes to 0.3, and Bevy brings it to 1, so its compensation is log2(0.3).
//! The Exposure setting moves it from there, as noolith.Exposure did.
//!
//! With Eye adaptation off, the camera keeps its fixed exposure, halved the
//! same way, the setting's stops added. The tonemapping that follows is
//! ACES, as Unreal's filmic tonemapper's is (`level.rs`).

use bevy::camera::Exposure;
use bevy::curve::LinearSpline;
use bevy::post_process::auto_exposure::{
    AutoExposure, AutoExposureCompensationCurve, AutoExposurePlugin,
};
use bevy::prelude::*;

use crate::AppState;
use crate::level::{EV100, LevelPart};
use crate::shell::Shell;

/// X-Ray's brightness: where eye adaptation brought the average light.
const AVERAGE: f32 = 0.6;

/// How bright the levels are drawn, of X-Ray's brightness.
const BRIGHTNESS: f32 = 0.5;

pub struct ExposurePlugin;

impl Plugin for ExposurePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(AutoExposurePlugin)
            .init_resource::<Compensation>()
            .add_systems(Update, adapt_exposure.run_if(in_state(AppState::Playing)));
    }
}

/// The compensation curve, and the bias it was made for.
#[derive(Resource, Default)]
struct Compensation(Option<(f32, Handle<AutoExposureCompensationCurve>)>);

/// Eye adaptation as Unreal's, its average brought to a compensation.
fn eye_adaptation(compensation: Handle<AutoExposureCompensationCurve>) -> AutoExposure {
    AutoExposure {
        range: -8.0..=8.0,
        filter: 0.10..=0.90,
        speed_brighten: 3.0,
        speed_darken: 1.0,
        exponential_transition_distance: 1.5,
        compensation_curve: compensation,
        ..default()
    }
}

/// The same compensation (stops) however bright the scene.
fn constant(stops: f32) -> AutoExposureCompensationCurve {
    let curve = LinearSpline::new([vec2(-8.0, stops), vec2(8.0, stops)]);
    AutoExposureCompensationCurve::from_curve(curve).unwrap_or_default()
}

/// The compensation for the player's stops.
fn compensation_for(bias: f32) -> f32 {
    (AVERAGE * BRIGHTNESS).log2() + bias
}

/// The level's camera, with its exposure and eye adaptation.
type LevelCameras<'w, 's> = Query<
    'w,
    's,
    (Entity, &'static mut Exposure, Option<&'static AutoExposure>),
    (With<Camera3d>, With<LevelPart>),
>;

/// Gives the level's camera eye adaptation, or its fixed exposure, by the
/// settings.
fn adapt_exposure(
    mut commands: Commands,
    shell: Res<Shell>,
    mut compensation: ResMut<Compensation>,
    mut curves: ResMut<Assets<AutoExposureCompensationCurve>>,
    mut cameras: LevelCameras,
) {
    let adapting = shell.settings.is_on("noolith.EyeAdaptation");
    let bias = shell.settings.get("noolith.Exposure");
    let curve = match &compensation.0 {
        Some((made_for, curve)) if *made_for == bias => curve.clone(),
        _ => {
            let curve = curves.add(constant(compensation_for(bias)));
            compensation.0 = Some((bias, curve.clone()));
            curve
        }
    };
    // A higher EV100 is darker.
    let fixed = if adapting {
        EV100
    } else {
        EV100 - BRIGHTNESS.log2() - bias
    };
    for (camera, mut exposure, adaptation) in &mut cameras {
        if exposure.ev100 != fixed {
            exposure.ev100 = fixed;
        }
        match adaptation {
            Some(adaptation) if adapting && adaptation.compensation_curve == curve => {}
            _ if adapting => {
                commands
                    .entity(camera)
                    .insert(eye_adaptation(curve.clone()));
            }
            Some(_) => {
                commands.entity(camera).remove::<AutoExposure>();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_goes_to_half_x_rays_brightness_and_the_players_stops() {
        // Bevy brings the average light to 2^compensation.
        assert!((compensation_for(0.0).exp2() - 0.3).abs() < 1e-6);
        assert!((compensation_for(-1.0).exp2() - 0.15).abs() < 1e-6);
    }
}
