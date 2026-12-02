//! First-person player controller on Monorok's [`CharacterVirtual`]: walking,
//! sprinting, crouching (with overhead clearance probe), jumping, stair
//! step-up, slope snap, dynamic crate/door pushing, wading in water, flying,
//! noclip, camera view + FOV easing, and footstep emission. Port of
//! `ANoolithCharacter` (`NoolithCharacter.cpp` on `unreal-last`) and
//! `player.rs` (on `bevy-last`), backed by `noolith_game::player`.

use monorok::EngineContext;
use monorok::core::Vec3;
use monorok::ecs::Transform;
use monorok::input::KeyCode;
use monorok::physics::{
    BodyHandle, CharacterController, CharacterVirtual, JoltWorld, SpatialQueryFilter,
};
use noolith_data::anm::CameraPose;
use noolith_game::player::{
    self as rules, CROUCHED_HALF_HEIGHT, Controls, Footstep, HALF_HEIGHT, MAX_STEP_HEIGHT,
    Player as Rules, RADIUS, WALKABLE_FLOOR_Y, ground_search,
};
use noolith_game::surfaces::{Skip, Surfaces};

use crate::physics::LevelPhysics;
use crate::shell::Shell;
use crate::space;

/// Seconds the player waits at level start for ground collision to appear
/// beneath its feet before falling back to flying mode.
const MAX_GROUND_WAIT_S: f32 = 2.0;

/// Extracts X-Ray `(yaw, pitch)` in radians from a Monorok camera [`Transform`].
#[must_use]
pub fn view_angles(view: &Transform) -> (f32, f32) {
    let fwd = space::to_xray_direction(view.forward());
    let pitch = fwd[1].clamp(-0.999_99, 0.999_99).asin();
    let yaw = fwd[0].atan2(fwd[2]).rem_euclid(std::f32::consts::TAU);
    (yaw, pitch)
}

/// Builds a [`CharacterController`] whose total half-height from capsule center
/// to feet equals `total_half_height` (`HALF_HEIGHT` = `0.9 m`,
/// `CROUCHED_HALF_HEIGHT` = `0.55 m`).
#[must_use]
pub fn capsule_controller(total_half_height: f32) -> CharacterController {
    CharacterController {
        radius: RADIUS,
        half_height: (total_half_height - RADIUS).max(0.05),
        max_slope_cos: WALKABLE_FLOOR_Y,
        step_offset: MAX_STEP_HEIGHT,
        skin_width: 0.02,
    }
}

/// Builds a [`CharacterVirtual`] for `total_half_height`.
#[must_use]
pub fn character_virtual(total_half_height: f32) -> CharacterVirtual {
    CharacterVirtual {
        base: capsule_controller(total_half_height),
        stick_to_floor_step_down: 0.40,
        max_push_force_newtons: 650.0,
        character_mass_kg: rules::ACTOR_MASS,
    }
}

/// Live first-person player state on an active level.
#[derive(Clone, Debug)]
pub struct LevelPlayer {
    pub rules: Rules,
    /// Capsule middle in Monorok world space (metres).
    pub position: Vec3,
    has_start: bool,
    level_centre: Vec3,
    level_min_y: f32,
    level_top_y: f32,
    wait_elapsed: f32,
    last_space_down: bool,
    pub last_ground_body: Option<BodyHandle>,
    last_wade_xz: [f32; 2],
    last_wade_flotation: Option<f32>,
}

impl LevelPlayer {
    /// Creates the level's player from `player_start` (`(feet, yaw)`), the
    /// level's bounds `(min, max)`, or an explicit `--camera` / saved-game
    /// override.
    #[must_use]
    pub fn new(
        player_start: Option<(Vec3, f32)>,
        level_min: Vec3,
        level_max: Vec3,
        start_camera: Option<Transform>,
        saved_pose: Option<(Vec3, f32, f32)>,
    ) -> Self {
        let level_centre = (level_min + level_max) * 0.5;
        let level_min_y = level_min.y.min(level_centre.y - 10.0);
        let level_top_y = level_max.y.max(level_centre.y + 10.0) + 50.0;

        if let Some((feet, yaw, pitch)) = saved_pose {
            let rules = Rules::facing(yaw, pitch);
            return Self {
                rules,
                position: feet + Vec3::Y * HALF_HEIGHT,
                has_start: true,
                level_centre,
                level_min_y,
                level_top_y,
                wait_elapsed: 0.0,
                last_space_down: false,
                last_ground_body: None,
                last_wade_xz: [f32::INFINITY; 2],
                last_wade_flotation: None,
            };
        }

        if let Some(cam) = start_camera {
            let (yaw, pitch) = view_angles(&cam);
            let mut rules = Rules::facing(yaw, pitch);
            rules.place(false);
            rules.set_flying(true);
            let eye_offset = rules.eye_above_middle();
            return Self {
                rules,
                position: cam.position - Vec3::Y * eye_offset,
                has_start: true,
                level_centre,
                level_min_y,
                level_top_y,
                wait_elapsed: 0.0,
                last_space_down: false,
                last_ground_body: None,
                last_wade_xz: [f32::INFINITY; 2],
                last_wade_flotation: None,
            };
        }

        if let Some((feet, yaw)) = player_start {
            Self {
                rules: Rules::facing(yaw, 0.0),
                position: feet + Vec3::Y * HALF_HEIGHT,
                has_start: true,
                level_centre,
                level_min_y,
                level_top_y,
                wait_elapsed: 0.0,
                last_space_down: false,
                last_ground_body: None,
                last_wade_xz: [f32::INFINITY; 2],
                last_wade_flotation: None,
            }
        } else {
            Self {
                rules: Rules::facing(0.0, 0.0),
                position: Vec3::new(level_centre.x, level_max.y + 20.0, level_centre.z),
                has_start: false,
                level_centre,
                level_min_y,
                level_top_y,
                wait_elapsed: 0.0,
                last_space_down: false,
                last_ground_body: None,
                last_wade_xz: [f32::INFINITY; 2],
                last_wade_flotation: None,
            }
        }
    }

    /// World-space position of the player's feet (Monorok metres).
    #[must_use]
    pub fn feet(&self) -> Vec3 {
        self.position - Vec3::Y * self.rules.half_height()
    }

    /// World-space position of the player's eyes (Monorok metres).
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        self.position + Vec3::Y * self.rules.eye_above_middle()
    }

    /// Teleports the player's feet to `xray_feet` (X-Ray metres), snapping onto
    /// any walkable floor slab immediately around `xray_feet` (starting from
    /// waist height `0.95 m` so low vent/bunker ceilings are never pierced from
    /// above, then falling back to `2.2 m` only over open void) so AI-grid or
    /// patrol waypoints slightly beneath raised station floors never drop the
    /// capsule beneath the world.
    pub fn teleport(&mut self, xray_feet: [f32; 3], jolt: &JoltWorld) {
        let mono_feet = space::from_xray_position(xray_feet);
        self.position = mono_feet + Vec3::Y * self.rules.half_height();
        self.rules.velocity = [0.0; 3];
        self.has_start = true;
        if self.rules.waiting {
            self.rules.place(true);
        }
        if !self.rules.flying
            && !self.rules.noclip
            && let Some(floor_y) =
                Self::probe_walkable_floor_y(jolt, mono_feet, SpatialQueryFilter::DEFAULT)
        {
            self.position.y = floor_y + self.rules.half_height() + 0.01;
            self.rules.on_ground = true;
        }
    }

    fn probe_walkable_floor_y(
        jolt: &JoltWorld,
        feet: Vec3,
        filter: SpatialQueryFilter,
    ) -> Option<f32> {
        for (lift, dist) in [(0.95_f32, 8.0_f32), (2.2_f32, 12.0_f32)] {
            if let Some(hit) =
                jolt.cast_ray_filtered(feet + Vec3::Y * lift, Vec3::NEG_Y, dist, filter)
                && rules::walkable([hit.normal.x, hit.normal.y, -hit.normal.z])
            {
                return Some(hit.point.y);
            }
        }
        None
    }

    /// Teleports the player to an explicit X-Ray camera view (`noolith.Goto`).
    pub fn goto_xray(&mut self, xray_pos: [f32; 3], angles_deg: Option<(f32, f32)>) {
        let eye = space::from_xray_position(xray_pos);
        self.position = eye - Vec3::Y * self.rules.eye_above_middle();
        self.rules.velocity = [0.0; 3];
        if let Some((yaw_deg, pitch_deg)) = angles_deg {
            self.rules.yaw = yaw_deg.to_radians().rem_euclid(std::f32::consts::TAU);
            self.rules.pitch = pitch_deg.to_radians().clamp(-1.56, 1.56);
        }
        if self.rules.waiting {
            self.rules.place(false);
        }
        self.rules.set_flying(true);
    }

    /// Sets X-Ray actor heading (`db.actor:set_actor_direction`: `-heading` in
    /// X-Ray's clockwise convention).
    pub fn set_heading(&mut self, heading: f32) {
        self.rules.yaw = (-heading).rem_euclid(std::f32::consts::TAU);
    }

    /// Places the player onto walkable ground immediately after static level
    /// colliders and broadphase are built so initial camera, grass warm-up, and
    /// script `actor` spawn see the true ground height on Frame 0.
    pub fn place_initial(&mut self, jolt: &JoltWorld) {
        if self.rules.waiting {
            self.try_place_on_ground(jolt, 0.0);
        }
    }

    fn try_place_on_ground(&mut self, jolt: &JoltWorld, dt: f32) {
        let filter = SpatialQueryFilter::DEFAULT;
        let sweep_depth = (self.level_top_y - self.level_min_y + 60.0).max(500.0);
        if self.has_start {
            let feet = self.feet();
            if let Some(floor_y) = Self::probe_walkable_floor_y(jolt, feet, filter) {
                self.position.y = floor_y + HALF_HEIGHT + 0.01;
                self.rules.place(true);
                return;
            }
            let column_from = Vec3::new(feet.x, self.level_top_y, feet.z);
            if let Some(hit) = jolt.cast_ray_filtered(column_from, Vec3::NEG_Y, sweep_depth, filter)
                && rules::walkable([hit.normal.x, hit.normal.y, -hit.normal.z])
            {
                self.position = Vec3::new(feet.x, hit.point.y + HALF_HEIGHT + 0.01, feet.z);
                self.rules.place(true);
                return;
            }
        }
        for [ox, oz] in ground_search() {
            let probe_from = Vec3::new(
                self.level_centre.x + ox,
                self.level_top_y,
                self.level_centre.z - oz,
            );
            if let Some(hit) = jolt.cast_ray_filtered(probe_from, Vec3::NEG_Y, sweep_depth, filter)
                && rules::walkable([hit.normal.x, hit.normal.y, -hit.normal.z])
            {
                self.position =
                    Vec3::new(probe_from.x, hit.point.y + HALF_HEIGHT + 0.01, probe_from.z);
                self.rules.place(true);
                return;
            }
        }

        self.wait_elapsed += dt;
        if self.wait_elapsed >= MAX_GROUND_WAIT_S {
            self.rules.place(false);
        }
    }

    /// Samples keyboard + mouse controls and steps capsule movement against
    /// `physics`, returning a [`Footstep`] when one lands or completes a stride.
    pub fn step_movement(
        &mut self,
        dt: f32,
        controls_active: bool,
        shell: &Shell,
        physics: &mut LevelPhysics,
        surfaces: Option<&mut Surfaces>,
        ctx: &EngineContext,
    ) -> Option<Footstep> {
        let space_down = ctx.is_key_down(KeyCode::Space);
        let space_just_pressed = space_down && !self.last_space_down;
        self.last_space_down = space_down;

        if controls_active {
            let (dx, dy) = ctx.mouse_delta();
            if dx != 0.0 || dy != 0.0 {
                let sens = shell.settings.get("noolith.MouseSensitivity");
                self.rules.look(dx, dy, sens);
            }
        }

        let controls = if controls_active {
            let mut forward = 0.0;
            if ctx.is_key_down(KeyCode::KeyW) {
                forward += 1.0;
            }
            if ctx.is_key_down(KeyCode::KeyS) {
                forward -= 1.0;
            }
            let mut right = 0.0;
            if ctx.is_key_down(KeyCode::KeyD) {
                right += 1.0;
            }
            if ctx.is_key_down(KeyCode::KeyA) {
                right -= 1.0;
            }
            let ctrl_down =
                ctx.is_key_down(KeyCode::ControlLeft) || ctx.is_key_down(KeyCode::ControlRight);
            let shift_down =
                ctx.is_key_down(KeyCode::ShiftLeft) || ctx.is_key_down(KeyCode::ShiftRight);
            let mut up = 0.0;
            if ctx.is_key_down(KeyCode::KeyE) || space_down {
                up += 1.0;
            }
            if ctx.is_key_down(KeyCode::KeyQ) || ctrl_down {
                up -= 1.0;
            }
            Controls {
                forward,
                right,
                up,
                jump: space_just_pressed,
                crouch: ctrl_down,
                sprint: shift_down,
            }
        } else {
            Controls::default()
        };

        let walk_speed = {
            let s = shell.settings.get("noolith.WalkSpeed");
            if s > 0.05 { s } else { 1.4 }
        };
        self.step_with_controls(dt, &controls, walk_speed, &mut physics.jolt, surfaces)
    }

    /// Pure physics/kinematic movement step for `controls` (callable directly
    /// from headless unit tests without an `EngineContext` window).
    pub fn step_with_controls(
        &mut self,
        dt: f32,
        controls: &Controls,
        walk_speed: f32,
        jolt: &mut JoltWorld,
        surfaces: Option<&mut Surfaces>,
    ) -> Option<Footstep> {
        if dt <= 0.0 {
            return None;
        }
        if self.rules.waiting {
            self.try_place_on_ground(jolt, dt);
            if self.rules.waiting {
                return None;
            }
        }

        if !self.rules.flying && !self.rules.noclip && self.position.y < self.level_min_y - 5.0 {
            self.has_start = true;
            self.try_place_on_ground(jolt, 0.0);
        }

        let filter = SpatialQueryFilter::DEFAULT;
        let wants_crouch = self.rules.wants_crouch(controls);
        if wants_crouch && !self.rules.crouched {
            self.rules.crouched = true;
            if self.rules.on_ground {
                self.position.y -= HALF_HEIGHT - CROUCHED_HALF_HEIGHT;
            }
        } else if !wants_crouch && self.rules.crouched {
            let stand_cyl_half = (HALF_HEIGHT - RADIUS).max(0.05);
            let cv_crouched = character_virtual(CROUCHED_HALF_HEIGHT);
            let clear = !self.rules.collides()
                || cv_crouched.can_stand_up(jolt, self.position, stand_cyl_half, filter);
            if clear {
                if self.rules.on_ground {
                    self.position.y += HALF_HEIGHT - CROUCHED_HALF_HEIGHT;
                }
                self.rules.crouched = false;
            }
        }

        if self.rules.on_ground
            && !self.rules.flying
            && let Some(surf) = surfaces
        {
            let feet = self.feet();
            let dx = feet.x - self.last_wade_xz[0];
            let dz = feet.z - self.last_wade_xz[1];
            if dx * dx + dz * dz >= 0.18 * 0.18 {
                self.last_wade_xz = [feet.x, feet.z];
                let foot_unreal = space::unreal_position(feet);
                self.last_wade_flotation = surf
                    .find_surface(foot_unreal, 160.0, 20.0, Skip::None)
                    .filter(|hit| hit.liquid)
                    .and_then(|hit| hit.material.and_then(|idx| surf.material(idx)))
                    .map(|mtl| mtl.flotation);
            }
            if let Some(flotation) = self.last_wade_flotation {
                self.rules.wade(flotation, dt);
            }
        }

        let desired_xray = self.rules.accelerate(controls, dt, walk_speed);
        let desired_mono = space::xray_direction(desired_xray);

        if !self.rules.collides() {
            self.position += desired_mono * dt;
            self.last_ground_body = None;
            return self.rules.moved([0.0; 3], false, self.feet().y, dt);
        }

        if self.rules.flying {
            let mut fly_ctrl = capsule_controller(self.rules.half_height());
            fly_ctrl.step_offset = 0.0;
            let mv =
                fly_ctrl.move_and_slide_filtered(jolt, self.position, desired_mono * dt, filter);
            let actual_vel = (mv.new_position - self.position) / dt;
            let blocked_mono = actual_vel - desired_mono;
            self.position = mv.new_position;
            self.last_ground_body = None;
            return self.rules.moved(
                space::to_xray_direction(blocked_mono),
                false,
                self.feet().y,
                dt,
            );
        }

        let mut cv = character_virtual(self.rules.half_height());
        // We compute X-Ray's exact mass-ratio impulse below when colliding with a loose prop.
        cv.max_push_force_newtons = 0.0;
        let horiz = Vec3::new(desired_mono.x, 0.0, desired_mono.z);
        let horiz_len = horiz.length();
        if horiz_len > 1e-5 {
            let dir = horiz / horiz_len;
            let probe = cv.base.capsule_shape();
            if let Some(hit) =
                jolt.cast_shape_filtered(self.position, probe, dir, horiz_len + 0.04, filter)
                && hit.normal.y < cv.base.max_slope_cos
                && let Some(body) = jolt.body(hit.body)
                && body.inv_mass > 0.0
                && !body.is_sensor
            {
                let into = Vec3::new(-hit.normal.x, 0.0, -hit.normal.z).normalize_or_zero();
                if into != Vec3::ZERO {
                    let player_speed_into = desired_mono.dot(into);
                    let body_speed_away = body.velocity.dot(into);
                    let body_mass = 1.0 / body.inv_mass;
                    let impulse = rules::push(player_speed_into, body_speed_away, body_mass);
                    if impulse > 0.0 {
                        let hit_body = hit.body;
                        let hit_point = hit.point;
                        jolt.apply_impulse_at_point(hit_body, into * impulse, hit_point);
                    }
                }
            }
        }

        let res = cv.extended_update(
            jolt,
            self.position,
            desired_mono * dt,
            self.rules.on_ground,
            dt,
            filter,
        );
        let mut next_pos = res.new_position;
        if res.grounded {
            next_pos += Vec3::new(
                res.platform_point_velocity.x * dt,
                0.0,
                res.platform_point_velocity.z * dt,
            );
            if res.platform_yaw_delta_rad.abs() > 1e-6 {
                self.rules.yaw =
                    (self.rules.yaw - res.platform_yaw_delta_rad).rem_euclid(std::f32::consts::TAU);
            }
        }
        let actual_vel = (next_pos - self.position) / dt;
        let mut blocked_mono = actual_vel - desired_mono;
        if res.grounded {
            blocked_mono.y = 0.0;
        }
        self.position = next_pos;
        self.last_ground_body = res.ground_body;

        self.rules.moved(
            space::to_xray_direction(blocked_mono),
            res.grounded,
            self.feet().y,
            dt,
        )
    }

    /// Updates `ctx.environment.camera_eye`, `camera_target`, and
    /// `fov_y_degrees`, applying optional anomaly camera shake and `.anm`
    /// scripted camera effectors.
    pub fn sync_camera(
        &mut self,
        dt: f32,
        shell: &Shell,
        viewport: (u32, u32),
        shake_pitch_roll: (f32, f32),
        cam_effector: impl FnOnce(CameraPose) -> Option<CameraPose>,
        ctx: &mut EngineContext,
    ) -> Transform {
        let wanted_fov = shell.settings.get("noolith.FOV");
        let horiz_fov_deg = self.rules.update_view(wanted_fov, dt);
        let aspect = (viewport.0.max(1) as f32) / (viewport.1.max(1) as f32);
        // `Hor+` ultrawide scaling: keep vertical FOV calibrated to `16:9` on `21:9` / `32:9`
        // monitors so ultrawide displays gain horizontal peripheral vision instead of zooming in!
        let fov_ref_aspect = aspect.clamp(4.0 / 3.0, 16.0 / 9.0);
        let mut vert_fov_deg = rules::vertical_fov(horiz_fov_deg, fov_ref_aspect).to_degrees();

        let eye = self.eye();
        let fwd = space::xray_direction(self.rules.view());
        let mut cam_tf = space::transform_looking_to(eye, fwd, Vec3::Y);
        let (shake_pitch, shake_roll) = shake_pitch_roll;
        if shake_pitch.abs() > 1e-6 || shake_roll.abs() > 1e-6 {
            cam_tf.rotation = (cam_tf.rotation
                * space::quat_from_euler_yxz(0.0, shake_pitch, shake_roll))
            .normalize();
        }

        let base_pose = space::to_xray_camera(&cam_tf, vert_fov_deg);
        if let Some(applied) = cam_effector(base_pose) {
            let (eff_tf, eff_fov) = space::from_xray_camera(&applied);
            cam_tf = eff_tf;
            if eff_fov > 1.0 {
                vert_fov_deg = eff_fov;
            }
        }

        ctx.environment.camera_eye = cam_tf.position;
        ctx.environment.camera_target = cam_tf.position + cam_tf.forward();
        ctx.environment.fov_y_degrees = vert_fov_deg.clamp(10.0, 130.0);
        cam_tf
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monorok::physics::{ColliderShape, RigidBodyDesc};

    #[test]
    fn view_angles_round_trip_with_xray_view() {
        let (y0, p0) = view_angles(&space::xray_view([0.0; 3], 0.0, 0.0));
        assert!(y0.abs() < 1e-5 && p0.abs() < 1e-5);

        let view = space::xray_view([1.0, 2.0, 3.0], 90.0, 30.0);
        let (yaw, pitch) = view_angles(&view);
        assert!((yaw.to_degrees() - 90.0).abs() < 1e-3);
        assert!((pitch.to_degrees() - 30.0).abs() < 1e-3);
        let looks = space::xray_direction(Rules::facing(yaw, pitch).view());
        assert!((looks - view.forward()).length() < 1e-4);
    }

    #[test]
    fn capsule_heights_match_standing_and_crouched_clearance() {
        let stand = capsule_controller(HALF_HEIGHT);
        assert!((stand.half_height + stand.radius - HALF_HEIGHT).abs() < 1e-5);
        let crouch = capsule_controller(CROUCHED_HALF_HEIGHT);
        assert!((crouch.half_height + crouch.radius - CROUCHED_HALF_HEIGHT).abs() < 1e-5);

        let mut jolt = JoltWorld::new();
        // Floor at y = 0, low vent ceiling bottom at y = 1.35 m (< 1.8 m standing, > 1.1 m crouched).
        jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(0.0, -0.5, 0.0),
                velocity: Vec3::ZERO,
                half_extents: Vec3::new(10.0, 0.5, 10.0),
                inv_mass: 0.0,
                restitution: 0.0,
                friction: 0.8,
            },
            ColliderShape::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
        );
        jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(0.0, 1.85, 0.0),
                velocity: Vec3::ZERO,
                half_extents: Vec3::new(10.0, 0.5, 10.0),
                inv_mass: 0.0,
                restitution: 0.0,
                friction: 0.8,
            },
            ColliderShape::Box {
                half_extents: Vec3::new(10.0, 0.5, 10.0),
            },
        );

        let mut player = LevelPlayer::new(
            Some((Vec3::ZERO, 0.0)),
            Vec3::splat(-10.0),
            Vec3::splat(10.0),
            None,
            None,
        );
        // Place onto floor, crouch under the 1.35m ceiling, then release crouch: stays crouched!
        player.step_with_controls(
            1.0 / 60.0,
            &Controls {
                crouch: true,
                ..Controls::default()
            },
            1.0,
            &mut jolt,
            None,
        );
        assert!(!player.rules.waiting);
        assert!(player.rules.crouched);
        player.step_with_controls(1.0 / 60.0, &Controls::default(), 1.0, &mut jolt, None);
        assert!(
            player.rules.crouched,
            "low vent ceiling prevents standing up prematurely"
        );
    }

    #[test]
    fn player_walks_climbs_step_and_emits_footsteps() {
        let mut jolt = JoltWorld::new();
        jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(0.0, -0.5, 0.0),
                velocity: Vec3::ZERO,
                half_extents: Vec3::new(20.0, 0.5, 20.0),
                inv_mass: 0.0,
                restitution: 0.0,
                friction: 0.8,
            },
            ColliderShape::Box {
                half_extents: Vec3::new(20.0, 0.5, 20.0),
            },
        );
        // 0.30 m stair step ahead along -Z (X-Ray +Z).
        jolt.add_shaped_body(
            RigidBodyDesc {
                position: Vec3::new(0.0, 0.15, -2.5),
                velocity: Vec3::ZERO,
                half_extents: Vec3::new(4.0, 0.15, 2.0),
                inv_mass: 0.0,
                restitution: 0.0,
                friction: 0.8,
            },
            ColliderShape::Box {
                half_extents: Vec3::new(4.0, 0.15, 2.0),
            },
        );

        let mut player = LevelPlayer::new(
            Some((Vec3::ZERO, 0.0)),
            Vec3::splat(-20.0),
            Vec3::splat(20.0),
            None,
            None,
        );
        let mut steps = 0usize;
        for _ in 0..90 {
            if player
                .step_with_controls(
                    1.0 / 60.0,
                    &Controls {
                        forward: 1.0,
                        ..Controls::default()
                    },
                    1.0,
                    &mut jolt,
                    None,
                )
                .is_some()
            {
                steps += 1;
            }
        }
        assert!(steps >= 2, "expected walking footsteps, got {steps}");
        assert!(
            player.feet().y > 0.25,
            "expected player to climb 0.30m step, feet={:?}",
            player.feet()
        );
    }
}
