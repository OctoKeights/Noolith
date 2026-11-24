//! The player's head-mounted torch on Monorok: reads `[torch_definition]` via
//! `noolith_game::torch::TorchDef`, lags the player's view (`Torch::update`),
//! and drives a shadow-casting [`SpotLight`] beam plus a soft [`PointLight`]
//! omni glow in `ctx.world`. Port of `NoolithTorch.cpp` (on `unreal-last`) and
//! `torch.rs` (on `bevy-last`).

use std::path::Path;

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::{Entity, PointLight, SpotLight, Transform};
use noolith_game::torch::{Torch, TorchDef};

use crate::lamps::lumens_of;
use crate::space;

/// Live player torch state on an active level.
pub struct PlayerTorch {
    pub def: TorchDef,
    pub torch: Torch,
    spot_entity: Option<Entity>,
    omni_entity: Option<Entity>,
}

impl PlayerTorch {
    /// Reads `[torch_definition]` for `game_dir` and creates the torch,
    /// switching it on immediately when `start_on` (`--torch`) is set.
    #[must_use]
    pub fn load(game_dir: &Path, start_on: bool, yaw: f32, pitch: f32) -> Self {
        let def = TorchDef::read(game_dir);
        let mut torch = Torch::new(&def);
        if start_on {
            let _ = torch.switch(true, yaw, pitch);
        }
        Self {
            def,
            torch,
            spot_entity: None,
            omni_entity: None,
        }
    }

    #[must_use]
    pub fn is_on(&self) -> bool {
        self.torch.on
    }

    /// Toggles the torch on/off, returning the click sound name (`snd_turn_on`
    /// or `snd_turn_off`) when configured.
    pub fn toggle(&mut self, yaw: f32, pitch: f32) -> Option<String> {
        let target = !self.torch.on;
        self.set_on(target, yaw, pitch)
    }

    /// Switches the torch to `on`, returning the click sound name if changed.
    pub fn set_on(&mut self, on: bool, yaw: f32, pitch: f32) -> Option<String> {
        if !self.torch.switch(on, yaw, pitch) {
            return None;
        }
        let snd = if on {
            &self.def.sound_on
        } else {
            &self.def.sound_off
        };
        (!snd.is_empty()).then(|| snd.clone())
    }

    /// Updates or despawns the torch's `SpotLight` and `PointLight` entities in
    /// `ctx.world`.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        eye: Vec3,
        yaw: f32,
        pitch: f32,
        dt: f32,
        lamp_intensity: f32,
        cast_shadows: bool,
        ctx: &mut EngineContext,
    ) {
        if !self.torch.on {
            self.despawn(ctx);
            return;
        }

        let beam = self.torch.update(yaw, pitch, dt);
        let spot_pos = eye + space::xray_direction(beam.from);
        let spot_dir = space::xray_direction(beam.direction).normalize_or_zero();
        let omni_pos = eye + space::xray_direction(beam.omni);

        let spot_max = self.def.colour.into_iter().fold(0.0f32, f32::max);
        if spot_max > 1e-4 && self.def.range > 0.05 {
            let spot_color = Vec3::new(
                self.def.colour[0] / spot_max,
                self.def.colour[1] / spot_max,
                self.def.colour[2] / spot_max,
            );
            let outer_cone = (self.def.spot_angle.to_radians() * 0.5).clamp(0.08, 1.45);
            let spot_light = SpotLight {
                color: spot_color,
                intensity_lumens: lumens_of(spot_max * lamp_intensity * 2.5, self.def.range),
                range_m: self.def.range,
                inner_cone_rad: outer_cone * 0.72,
                outer_cone_rad: outer_cone,
                source_radius_m: 0.03,
                cast_shadows,
            };
            let spot_tf = space::transform_looking_to(
                spot_pos,
                if spot_dir == Vec3::ZERO {
                    Vec3::NEG_Z
                } else {
                    spot_dir
                },
                Vec3::Y,
            );
            let tick = ctx.world.tick;
            match self.spot_entity {
                Some(ent) => {
                    ctx.world.transforms.insert_tracked(ent, spot_tf, tick);
                    ctx.world.spot_lights.insert_tracked(ent, spot_light, tick);
                }
                None => {
                    let ent = ctx.world.spawn();
                    ctx.world.transforms.insert_tracked(ent, spot_tf, tick);
                    ctx.world.spot_lights.insert_tracked(ent, spot_light, tick);
                    self.spot_entity = Some(ent);
                }
            }
        }

        let omni_max = self.def.omni_colour.into_iter().fold(0.0f32, f32::max);
        if omni_max > 1e-4 && self.def.omni_range > 0.05 {
            let omni_color = Vec3::new(
                self.def.omni_colour[0] / omni_max,
                self.def.omni_colour[1] / omni_max,
                self.def.omni_colour[2] / omni_max,
            );
            let omni_light = PointLight {
                color: omni_color,
                intensity_lumens: lumens_of(omni_max * lamp_intensity, self.def.omni_range),
                range_m: self.def.omni_range,
                source_radius_m: 0.04,
                cast_shadows: false,
            };
            let tick = ctx.world.tick;
            match self.omni_entity {
                Some(ent) => {
                    ctx.world.transforms.insert_tracked(
                        ent,
                        Transform::from_position(omni_pos),
                        tick,
                    );
                    ctx.world.point_lights.insert_tracked(ent, omni_light, tick);
                }
                None => {
                    let ent = ctx.spawn_point_light(omni_pos, omni_light);
                    self.omni_entity = Some(ent);
                }
            }
        }
    }

    pub fn despawn(&mut self, ctx: &mut EngineContext) {
        if let Some(ent) = self.spot_entity.take() {
            ctx.world.despawn(ent);
        }
        if let Some(ent) = self.omni_entity.take() {
            ctx.world.despawn(ent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn torch_toggles_and_drives_spot_and_omni_lights_in_monorok() {
        let mut ctx = EngineContext::default();
        let mut pt = PlayerTorch::load(&PathBuf::from("/tmp/no_such_game"), false, 0.0, 0.0);
        pt.def.sound_on = "device\\torch_on".to_owned();
        pt.def.sound_off = "device\\torch_off".to_owned();

        assert!(!pt.is_on());
        assert_eq!(pt.toggle(0.0, 0.0).as_deref(), Some("device\\torch_on"));
        assert!(pt.is_on());

        pt.step(
            Vec3::new(0.0, 1.7, 0.0),
            0.2,
            -0.1,
            1.0 / 60.0,
            1.0,
            true,
            &mut ctx,
        );
        assert_eq!(ctx.world.spot_lights.len(), 1);
        assert_eq!(ctx.world.point_lights.len(), 1);

        assert_eq!(pt.toggle(0.2, -0.1).as_deref(), Some("device\\torch_off"));
        pt.step(
            Vec3::new(0.0, 1.7, 0.0),
            0.2,
            -0.1,
            1.0 / 60.0,
            1.0,
            true,
            &mut ctx,
        );
        assert_eq!(ctx.world.spot_lights.len(), 0);
        assert_eq!(ctx.world.point_lights.len(), 0);
    }
}
