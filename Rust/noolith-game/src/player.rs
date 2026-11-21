//! The player on foot: walking, sprinting, crouching, jumping, flying and
//! noclip, the view, and when a footstep falls. The port of
//! `ANoolithCharacter` (NoolithCharacter.cpp, on the `unreal-last` branch)
//! without its torch and hands, which come with theirs.
//!
//! Unreal's own `UCharacterMovementComponent` moved the character, set up
//! with Noolith's numbers. Its rules for the velocity are ported here too
//! (`CalcVelocity`, `ApplyVelocityBraking`, the falling's air control and
//! gravity, with Unreal's defaults where Noolith set nothing), so the player
//! speeds up, stops and turns as it did. The front end moves the player's
//! capsule through the level with them (`accelerate`, then `moved` with what
//! the level let through), and draws the view.
//!
//! In X-Ray's space: metres, y up, z forward, x right. A yaw of 0 looks along
//! z, and turns to the right as it grows; the pitch looks up. Angles are in
//! radians unless they say degrees.

/// Roughly a person: a capsule 1.8 m tall and 70 cm across, with the eyes
/// 70 cm above its middle.
pub const RADIUS: f32 = 0.35;
pub const HALF_HEIGHT: f32 = 0.9;
/// The capsule's half height when crouched. The eyes stay 70 cm above its
/// middle, so they drop 35 cm.
pub const CROUCHED_HALF_HEIGHT: f32 = 0.55;
pub const EYE_ABOVE_MIDDLE: f32 = 0.7;
/// m/s.
pub const WALK_SPEED: f32 = 3.0;
pub const SPRINT_SPEED: f32 = 5.5;
pub const CROUCH_SPEED: f32 = 1.5;
pub const FLY_SPEED: f32 = 15.0;
pub const FLY_SPRINT_SPEED: f32 = 50.0;
/// The speed a jump starts upwards with.
pub const JUMP_SPEED: f32 = 4.2;
/// How much of the acceleration is left in the air.
pub const AIR_CONTROL: f32 = 0.3;

/// Unreal's defaults, in metres: its gravity, `MaxAcceleration`,
/// `BrakingDecelerationWalking`, `GroundFriction`, `BrakingFrictionFactor`,
/// half its physics volume's `FluidFriction` (the friction of flying),
/// `MaxStepHeight`, and `WalkableFloorZ` (a floor up to about 45 degrees).
pub const GRAVITY: f32 = 9.8;
pub const MAX_ACCELERATION: f32 = 20.48;
pub const BRAKING_WALKING: f32 = 20.48;
pub const GROUND_FRICTION: f32 = 8.0;
pub const BRAKING_FRICTION_FACTOR: f32 = 2.0;
pub const FLYING_FRICTION: f32 = 0.15;
/// Noolith's `BrakingDecelerationFlying`.
pub const BRAKING_FLYING: f32 = 40.0;
pub const MAX_STEP_HEIGHT: f32 = 0.45;
pub const WALKABLE_FLOOR_Y: f32 = 0.71;
/// Braking stops a speed below this (`BRAKE_TO_STOP_VELOCITY`).
const BRAKE_TO_STOP: f32 = 0.1;
/// Braking is worked out in steps of at most this (`BrakingSubStepTime`).
const BRAKING_STEP: f32 = 1.0 / 33.0;

/// Degrees the view turns for one count of the mouse at a sensitivity of 1:
/// Unreal's mouse axis scale of 0.07 times its yaw and pitch scales of 2.5.
pub const DEGREES_PER_COUNT: f32 = 0.175;
/// The furthest the view looks up or down (Unreal's `ViewPitchMax`).
const PITCH_LIMIT: f32 = 89.9;

/// How far the view sinks when the player dies, and how fast (m, m/s).
const DEATH_SINK: f32 = 1.4;
const DEATH_SINK_SPEED: f32 = 2.2;
/// How fast the field of view eases to the one wanted (`FInterpTo`'s speed).
const FOV_EASE: f32 = 12.0;

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}

fn normal(a: V3) -> V3 {
    let size = length(a);
    if size > 1e-8 {
        scale(a, 1.0 / size)
    } else {
        [0.0; 3]
    }
}

fn clamped(a: V3, max: f32) -> V3 {
    let size = length(a);
    if size > max && size > 0.0 {
        scale(a, max / size)
    } else {
        a
    }
}

/// `UCharacterMovementComponent::ApplyVelocityBraking`: the velocity slowed
/// by friction and a steady deceleration, to a stop.
fn brake(mut velocity: V3, friction: f32, braking: f32, dt: f32) -> V3 {
    let friction = (friction * BRAKING_FRICTION_FACTOR).max(0.0);
    let braking = braking.max(0.0);
    if dot(velocity, velocity) == 0.0 || (friction == 0.0 && braking == 0.0) || dt < 1e-6 {
        return velocity;
    }
    let old = velocity;
    let against = scale(normal(velocity), -braking);
    let mut left = dt;
    while left >= 1e-6 {
        let step = if left > BRAKING_STEP && friction > 0.0 {
            BRAKING_STEP.min(left * 0.5)
        } else {
            left
        };
        left -= step;
        velocity = add(
            velocity,
            scale(add(scale(velocity, -friction), against), step),
        );
        if dot(velocity, old) <= 0.0 {
            return [0.0; 3];
        }
    }
    let speed_squared = dot(velocity, velocity);
    if speed_squared <= 1e-8 || (braking > 0.0 && speed_squared <= BRAKE_TO_STOP * BRAKE_TO_STOP) {
        return [0.0; 3];
    }
    velocity
}

/// `UCharacterMovementComponent::CalcVelocity`: the velocity after `dt` of
/// an acceleration, held to a top speed; with none (or above the top speed)
/// it brakes. Friction turns the velocity towards the acceleration; in a
/// fluid (flying) it slows it too.
pub fn calc_velocity(
    mut velocity: V3,
    acceleration: V3,
    max_speed: f32,
    friction: f32,
    fluid: bool,
    braking: f32,
    dt: f32,
) -> V3 {
    let friction = friction.max(0.0);
    let exceeding = |v: V3, max: f32| dot(v, v) > max * max * 1.01;
    let still = dot(acceleration, acceleration) == 0.0;
    let over = exceeding(velocity, max_speed);
    if still || over {
        let old = velocity;
        velocity = brake(velocity, friction, braking, dt);
        // Braking doesn't take it below the top speed it started above.
        if over && dot(velocity, velocity) < max_speed * max_speed && dot(acceleration, old) > 0.0 {
            velocity = scale(normal(old), max_speed);
        }
    } else {
        let towards = scale(normal(acceleration), length(velocity));
        let turn = (dt * friction).min(1.0);
        velocity = add(velocity, scale(add(towards, scale(velocity, -1.0)), turn));
    }
    if fluid {
        velocity = scale(velocity, 1.0 - (friction * dt).min(1.0));
    }
    if !still {
        let max = if exceeding(velocity, max_speed) {
            length(velocity)
        } else {
            max_speed
        };
        velocity = clamped(add(velocity, scale(acceleration, dt)), max);
    }
    velocity
}

/// A walking velocity (level) carried along a floor of this normal, keeping
/// its speed over the ground as Unreal's walking does
/// (`ComputeGroundMovementDelta`).
pub fn along_floor(velocity: V3, floor: V3) -> V3 {
    if floor[1] <= 1e-4 {
        return velocity;
    }
    let level = [velocity[0], 0.0, velocity[2]];
    [velocity[0], -dot(floor, level) / floor[1], velocity[2]]
}

/// Whether a floor of this normal can be walked on.
pub fn walkable(floor: V3) -> bool {
    floor[1] >= WALKABLE_FLOOR_Y
}

/// The actor's mass (kg): X-Ray's `ph_mass`.
pub const ACTOR_MASS: f32 = 80.0;

/// How hard the player pushes a body the physics moves, when it walks into
/// it: the impulse (N s) to give the body along the way into it.
///
/// X-Ray's actor is a body among the others, of 80 kg, and what it walks
/// into moves off as two bodies meeting do. Unreal's character pushed with
/// its engine's fixed forces instead (`ApplyImpactPhysicsForces`: 5 N s to
/// start a body, then 7500 N), which were never tried there and would throw
/// a 10 kg box off at 12 m/s. So this is X-Ray's: the body is brought to
/// the speed the two would share, the player's speed into it by the actor's
/// part of their mass, if it isn't already moving away as fast.
pub fn push(player_speed_into: f32, body_speed_away: f32, body_mass: f32) -> f32 {
    let shared = player_speed_into.max(0.0) * ACTOR_MASS / (ACTOR_MASS + body_mass.max(0.0));
    (body_mass * (shared - body_speed_away)).max(0.0)
}

/// The vertical field of view (radians) of a horizontal one in degrees, at
/// the screen's width over its height: Unreal's field of view was across.
pub fn vertical_fov(horizontal_degrees: f32, aspect: f32) -> f32 {
    2.0 * ((horizontal_degrees.to_radians() * 0.5).tan() / aspect.max(1e-3)).atan()
}

/// The horizontal field of view (degrees) of a vertical one in degrees:
/// X-Ray's fields of view, such as a scope's, are vertical.
pub fn horizontal_fov(vertical_degrees: f32, aspect: f32) -> f32 {
    (2.0 * ((vertical_degrees.to_radians() * 0.5).tan() * aspect).atan()).to_degrees()
}

/// X-Ray's `psHUD_FOV`: the hands and the weapon in them are drawn with a
/// field of view of their own, this much of the view's (up and down).
pub const HUD_FOV: f32 = 0.45;

/// How much wider and taller the hands are drawn across the view, for the
/// picture X-Ray's field of view for them gives (`CRender::Render`'s HUD
/// projection), from the view's field of view up and down (radians).
pub fn hud_scale(vertical_fov: f32) -> f32 {
    (vertical_fov * 0.5).tan() / (vertical_fov * HUD_FOV * 0.5).tan()
}

/// Where to look for ground to stand on, when a level has no player start:
/// offsets (x, z) from the middle of the level, the middle first and then
/// rings of eight, 20 m further out each time (`PlaceInLevel`).
pub fn ground_search() -> impl Iterator<Item = [f32; 2]> {
    (0..8).flat_map(|ring| {
        let steps = if ring == 0 { 1 } else { 8 };
        (0..steps).map(move |step| {
            let angle = std::f32::consts::TAU * step as f32 / steps as f32;
            let out = ring as f32 * 20.0;
            [angle.cos() * out, angle.sin() * out]
        })
    })
}

/// What the player asks for this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    /// -1 to 1: W and S.
    pub forward: f32,
    /// D and A.
    pub right: f32,
    /// While flying: E or Space, and Q or Ctrl.
    pub up: f32,
    /// Space, pressed this frame.
    pub jump: bool,
    /// Ctrl, held.
    pub crouch: bool,
    /// Shift, held.
    pub sprint: bool,
}

/// How a footstep is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Walk,
    Run,
    Crouch,
    Land,
}

/// A footstep to play, under the feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footstep {
    pub step: Step,
    pub volume: f32,
}

/// The player.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    /// m/s.
    pub velocity: V3,
    pub yaw: f32,
    pub pitch: f32,
    /// Held out of the world until the level is under it: no gravity, no
    /// collision, no movement.
    pub waiting: bool,
    pub flying: bool,
    /// Flying through walls.
    pub noclip: bool,
    pub on_ground: bool,
    pub crouched: bool,
    pub dead: bool,
    /// What the actor's condition allows (`CActorCondition`): no walking when
    /// exhausted or far too heavy, no sprinting when out of breath.
    pub cant_walk: bool,
    pub cant_sprint: bool,
    /// How much of gravity pulls: a tenth in a no-gravity zone, as Unreal's
    /// `GravityScale` there.
    pub gravity_scale: f32,
    sprinting: bool,
    jumped: bool,
    /// Metres walked since the last footstep.
    step_distance: f32,
    /// The height a fall started from.
    fall_start: f32,
    death_sink: f32,
    /// Horizontal degrees; 0 until the first frame.
    fov: f32,
    /// Aiming down the sights: the field of view to ease to, 0 for none.
    pub zoom_fov: f32,
    /// Degrees a second the view turns, for the weapon's spread.
    pub angular_velocity: f32,
    last_view: [f32; 2],
}

impl Default for Player {
    fn default() -> Player {
        Player {
            velocity: [0.0; 3],
            yaw: 0.0,
            pitch: 0.0,
            waiting: true,
            gravity_scale: 1.0,
            flying: false,
            noclip: false,
            on_ground: false,
            crouched: false,
            dead: false,
            cant_walk: false,
            cant_sprint: false,
            sprinting: false,
            jumped: false,
            step_distance: 0.0,
            fall_start: 0.0,
            death_sink: 0.0,
            fov: 0.0,
            zoom_fov: 0.0,
            angular_velocity: 0.0,
            last_view: [0.0; 2],
        }
    }
}

impl Player {
    /// A player facing `yaw`, held until it is placed.
    pub fn facing(yaw: f32, pitch: f32) -> Player {
        Player {
            yaw,
            pitch,
            last_view: [yaw, pitch],
            ..Player::default()
        }
    }

    /// Puts the player into the level (`PlaceAt`, `PlaceInLevel`): walking if
    /// ground was found to stand on, and flying if not.
    pub fn place(&mut self, ground: bool) {
        self.waiting = false;
        self.flying |= !ground;
        self.on_ground = ground && !self.flying;
        self.velocity = [0.0; 3];
    }

    /// `noolith.Fly`: landing again ends noclip.
    pub fn set_flying(&mut self, flying: bool) {
        self.flying = flying;
        if flying {
            self.on_ground = false;
        } else {
            self.noclip = false;
        }
    }

    /// `noolith.Noclip`: through walls, flying.
    pub fn set_noclip(&mut self, noclip: bool) {
        self.noclip = noclip;
        if noclip {
            self.set_flying(true);
        }
    }

    /// Whether the level stops the player.
    pub fn collides(&self) -> bool {
        !self.waiting && !self.noclip
    }

    /// Dead: no moving or looking, and the view sinks to the ground. Alive
    /// again (a game loaded), the view is back where it belongs.
    pub fn set_dead(&mut self, dead: bool) {
        if self.dead == dead {
            return;
        }
        self.dead = dead;
        self.cant_walk = dead;
        if dead {
            self.sprinting = false;
            self.velocity = [0.0; 3];
        } else {
            self.death_sink = 0.0;
        }
    }

    pub fn set_movement_limits(&mut self, cant_walk: bool, cant_sprint: bool) {
        self.cant_walk = cant_walk || self.dead;
        self.cant_sprint = cant_sprint;
    }

    /// Sprinting now (X-Ray's mcSprint).
    pub fn is_sprinting(&self) -> bool {
        self.sprinting && !self.cant_sprint
    }

    /// Whether a jump started since this was last asked.
    pub fn take_jumped(&mut self) -> bool {
        std::mem::take(&mut self.jumped)
    }

    /// Turns the view by the mouse's counts, right and down.
    pub fn look(&mut self, right: f32, down: f32, sensitivity: f32) {
        if self.dead {
            return;
        }
        let turn = (DEGREES_PER_COUNT * sensitivity).to_radians();
        self.yaw = (self.yaw + right * turn).rem_euclid(std::f32::consts::TAU);
        let limit = PITCH_LIMIT.to_radians();
        self.pitch = (self.pitch - down * turn).clamp(-limit, limit);
    }

    /// Turns the view by the weapon's recoil, up and to the right (radians): as
    /// Unreal's control rotation was turned, a dead player's too.
    pub fn recoil(&mut self, up: f32, right: f32) {
        self.yaw = (self.yaw + right).rem_euclid(std::f32::consts::TAU);
        let limit = PITCH_LIMIT.to_radians();
        self.pitch = (self.pitch + up).clamp(-limit, limit);
    }

    /// The way the player faces, level.
    pub fn forward(&self) -> V3 {
        [self.yaw.sin(), 0.0, self.yaw.cos()]
    }

    pub fn right(&self) -> V3 {
        [self.yaw.cos(), 0.0, -self.yaw.sin()]
    }

    /// The way the view looks.
    pub fn view(&self) -> V3 {
        let level = self.pitch.cos();
        [
            self.yaw.sin() * level,
            self.pitch.sin(),
            self.yaw.cos() * level,
        ]
    }

    /// The capsule's half height now.
    pub fn half_height(&self) -> f32 {
        if self.crouched {
            CROUCHED_HALF_HEIGHT
        } else {
            HALF_HEIGHT
        }
    }

    /// How far the eyes are above the capsule's middle now.
    pub fn eye_above_middle(&self) -> f32 {
        EYE_ABOVE_MIDDLE - self.death_sink
    }

    /// Whether the player wants to be crouched: not while flying. The front
    /// end crouches at once and stands up when there's room.
    pub fn wants_crouch(&self, controls: &Controls) -> bool {
        controls.crouch && !self.flying && !self.waiting
    }

    /// The top speed now: `speed` is `noolith.WalkSpeed`. Unreal's crouched
    /// speed took no part in `speed`; nor could its dead be kept from
    /// crouch-walking, which is put right here.
    pub fn max_speed(&self, speed: f32) -> f32 {
        let speed = speed.max(0.1);
        if self.flying {
            (if self.sprinting {
                FLY_SPRINT_SPEED
            } else {
                FLY_SPEED
            }) * speed
        } else if self.cant_walk {
            0.0
        } else if self.crouched {
            CROUCH_SPEED
        } else if self.is_sprinting() {
            SPRINT_SPEED * speed
        } else {
            WALK_SPEED * speed
        }
    }

    /// The velocity after a frame of what the player asks: the one to move
    /// with. Walking stays level (the front end carries it along the floor,
    /// `along_floor`); a jump leaves the ground; in the air gravity pulls.
    pub fn accelerate(&mut self, controls: &Controls, dt: f32, speed: f32) -> V3 {
        if self.waiting || dt <= 0.0 {
            self.velocity = [0.0; 3];
            return self.velocity;
        }
        self.sprinting = controls.sprint && !self.dead;
        let max_speed = self.max_speed(speed);
        let level = add(
            scale(self.forward(), controls.forward),
            scale(self.right(), controls.right),
        );
        if self.flying {
            // Flying follows the view: look up to rise.
            let wish = add(
                add(
                    scale(self.view(), controls.forward),
                    scale(self.right(), controls.right),
                ),
                [0.0, controls.up, 0.0],
            );
            let acceleration = scale(clamped(wish, 1.0), MAX_ACCELERATION);
            self.velocity = calc_velocity(
                self.velocity,
                acceleration,
                max_speed,
                FLYING_FRICTION,
                true,
                BRAKING_FLYING,
                dt,
            );
            return self.velocity;
        }
        let acceleration = scale(clamped(level, 1.0), MAX_ACCELERATION);
        if self.on_ground && controls.jump && !self.cant_walk {
            self.velocity[1] = JUMP_SPEED;
            self.on_ground = false;
            self.jumped = true;
        }
        if self.on_ground {
            let walking = [self.velocity[0], 0.0, self.velocity[2]];
            self.velocity = calc_velocity(
                walking,
                acceleration,
                max_speed,
                GROUND_FRICTION,
                false,
                BRAKING_WALKING,
                dt,
            );
        } else {
            let old = self.velocity;
            let fall = self.velocity[1] - GRAVITY * self.gravity_scale * dt;
            let lateral = calc_velocity(
                [self.velocity[0], 0.0, self.velocity[2]],
                scale(acceleration, AIR_CONTROL),
                max_speed,
                0.0,
                false,
                0.0,
                dt,
            );
            self.velocity = [lateral[0], fall, lateral[2]];
            // A fall moves with the middle of the old and new velocities.
            return scale(add(old, self.velocity), 0.5);
        }
        self.velocity
    }

    /// Wading: on a "slow down" game material (water), the player is held
    /// back by a drag of 10000 (1 - flotation)^2 |v| v on the actor's 80 kg,
    /// limited to stopping it in one of X-Ray's physics steps of 20 ms
    /// (`CPHContactBodyEffector`). For the highest surface across the
    /// capsule's height, before `accelerate`.
    pub fn wade(&mut self, flotation: f32, dt: f32) {
        const MASS: f32 = 80.0;
        const PHYSICS_STEP: f32 = 0.02;
        if self.flying || !self.on_ground || dt <= 0.0 {
            return;
        }
        let effect = 10000.0 * (1.0 - flotation) * (1.0 - flotation);
        let mut t = 0.0;
        while t < dt {
            let step = PHYSICS_STEP.min(dt - t);
            let speed = self.velocity[0].hypot(self.velocity[2]);
            let removed = (speed * effect * step / MASS).min(1.0);
            self.velocity[0] -= self.velocity[0] * removed;
            self.velocity[2] -= self.velocity[2] * removed;
            t += PHYSICS_STEP;
        }
    }

    /// What came of the frame's move: what the level took from the velocity
    /// it moved with (the velocity after sliding along walls, floors and
    /// ceilings, less the one before), whether it stands on ground it can walk
    /// on, and how high its feet are. Returns the footstep that falls, if one does:
    /// one a stride (about two a second walking, three running), and one for
    /// landing from more than 40 cm, louder from higher.
    pub fn moved(&mut self, blocked: V3, on_ground: bool, feet: f32, dt: f32) -> Option<Footstep> {
        if self.waiting {
            return None;
        }
        let landed = on_ground && !self.on_ground && !self.flying;
        self.on_ground = on_ground && !self.flying;
        self.velocity = add(self.velocity, blocked);
        if self.on_ground {
            self.velocity[1] = 0.0;
        }
        let mut footstep = None;
        if landed {
            let drop = self.fall_start - feet;
            if drop > 0.4 {
                footstep = Some(Footstep {
                    step: Step::Land,
                    volume: (drop / 1.5).clamp(0.5, 1.5),
                });
            }
            self.step_distance = 0.0;
        }
        if self.flying || !self.on_ground {
            self.step_distance = 0.0;
            if !self.flying {
                self.fall_start = self.fall_start.max(feet);
            }
            return footstep;
        }
        self.fall_start = feet;
        let speed = self.velocity[0].hypot(self.velocity[2]);
        if speed < 0.3 {
            self.step_distance = 0.0;
            return footstep;
        }
        let run = self.sprinting && speed > WALK_SPEED * 1.2;
        let stride = if self.crouched {
            0.9
        } else if run {
            1.7
        } else {
            1.5
        };
        self.step_distance += speed * dt;
        if self.step_distance < stride {
            return footstep;
        }
        self.step_distance -= stride;
        let step = if self.crouched {
            Step::Crouch
        } else if run {
            Step::Run
        } else {
            Step::Walk
        };
        footstep.or(Some(Footstep { step, volume: 1.0 }))
    }

    /// The view's frame: the field of view (horizontal degrees) eased to the
    /// one wanted, or to the weapon's zoom, over about a quarter second; how
    /// fast the view turns; and the dead's view sinking. Returns the field
    /// of view.
    pub fn update_view(&mut self, wanted_fov: f32, dt: f32) -> f32 {
        let wanted = if self.zoom_fov > 0.0 {
            self.zoom_fov
        } else {
            wanted_fov.clamp(30.0, 140.0)
        };
        let gap = wanted - self.fov;
        self.fov = if self.fov <= 0.0 || gap * gap < 1e-8 {
            wanted
        } else {
            self.fov + gap * (dt * FOV_EASE).clamp(0.0, 1.0)
        };
        if dt > 0.0 {
            let turn = |from: f32, to: f32| {
                let pi = std::f32::consts::PI;
                ((to - from + pi).rem_euclid(2.0 * pi) - pi).to_degrees()
            };
            let yaw = turn(self.last_view[0], self.yaw);
            let pitch = turn(self.last_view[1], self.pitch);
            self.angular_velocity = yaw.hypot(pitch) / dt;
        }
        self.last_view = [self.yaw, self.pitch];
        if self.dead && self.death_sink < DEATH_SINK {
            self.death_sink += (DEATH_SINK - self.death_sink).min(DEATH_SINK_SPEED * dt);
        }
        self.fov
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn walking() -> Player {
        let mut player = Player::default();
        player.place(true);
        player
    }

    fn run(player: &mut Player, controls: Controls, seconds: f32) {
        let mut t = 0.0;
        while t < seconds {
            player.accelerate(&controls, DT, 1.0);
            let on_ground = player.on_ground;
            player.moved([0.0; 3], on_ground, 0.0, DT);
            t += DT;
        }
    }

    fn speed(player: &Player) -> f32 {
        player.velocity[0].hypot(player.velocity[2])
    }

    #[test]
    fn waits_until_placed() {
        let mut player = Player::default();
        let forward = Controls {
            forward: 1.0,
            ..Controls::default()
        };
        assert_eq!(player.accelerate(&forward, DT, 1.0), [0.0; 3]);
        assert!(!player.collides());
        player.place(false);
        assert!(player.flying && !player.on_ground && player.collides());
        let mut player = Player::default();
        player.place(true);
        assert!(!player.flying && player.on_ground);
    }

    #[test]
    fn walks_sprints_and_crouches_at_their_speeds() {
        let forward = Controls {
            forward: 1.0,
            ..Controls::default()
        };
        let mut player = walking();
        run(&mut player, forward, 1.0);
        assert!((speed(&player) - WALK_SPEED).abs() < 1e-3);
        // Along z, the way it faces.
        assert!(player.velocity[2] > 2.9 && player.velocity[0].abs() < 1e-4);

        run(
            &mut player,
            Controls {
                sprint: true,
                ..forward
            },
            1.0,
        );
        assert!((speed(&player) - SPRINT_SPEED).abs() < 1e-3);
        assert!(player.is_sprinting());
        player.cant_sprint = true;
        run(
            &mut player,
            Controls {
                sprint: true,
                ..forward
            },
            1.0,
        );
        assert!((speed(&player) - WALK_SPEED).abs() < 1e-3);

        player.crouched = true;
        run(&mut player, forward, 1.0);
        assert!((speed(&player) - CROUCH_SPEED).abs() < 1e-3);
        player.crouched = false;
        player.set_movement_limits(true, false);
        run(&mut player, forward, 1.0);
        assert_eq!(speed(&player), 0.0);
    }

    #[test]
    fn a_diagonal_is_no_faster() {
        let mut player = walking();
        let both = Controls {
            forward: 1.0,
            right: 1.0,
            ..Controls::default()
        };
        run(&mut player, both, 1.0);
        assert!((speed(&player) - WALK_SPEED).abs() < 1e-3);
        assert!((player.velocity[0] - player.velocity[2]).abs() < 1e-3);
    }

    #[test]
    fn speeds_up_and_stops_as_unreal_does() {
        // From rest, 20.48 m/s2: 3 m/s takes about 0.15 s.
        let forward = Controls {
            forward: 1.0,
            ..Controls::default()
        };
        let mut player = walking();
        run(&mut player, forward, 0.1);
        assert!(speed(&player) > 1.9 && speed(&player) < WALK_SPEED);
        run(&mut player, forward, 0.1);
        assert!((speed(&player) - WALK_SPEED).abs() < 1e-3);
        // Let go: friction of 16 a second and 20.48 m/s2 stop it within a
        // fifth of a second.
        run(&mut player, Controls::default(), 0.03);
        assert!(speed(&player) > 0.9 && speed(&player) < 1.2);
        run(&mut player, Controls::default(), 0.17);
        assert_eq!(speed(&player), 0.0);
    }

    #[test]
    fn braking_keeps_the_top_speed_it_started_above() {
        // Letting go of sprint while still walking forward: down to the
        // walk's speed, not below.
        let velocity = calc_velocity(
            [0.0, 0.0, 3.05],
            [0.0, 0.0, MAX_ACCELERATION],
            3.0,
            GROUND_FRICTION,
            false,
            BRAKING_WALKING,
            0.1,
        );
        assert!((length(velocity) - 3.0).abs() < 1e-4);
    }

    #[test]
    fn jumps_and_falls() {
        let mut player = walking();
        let jump = Controls {
            jump: true,
            ..Controls::default()
        };
        let velocity = player.accelerate(&jump, DT, 1.0);
        assert!(!player.on_ground && player.take_jumped() && !player.take_jumped());
        assert!((velocity[1] - (JUMP_SPEED - GRAVITY * DT * 0.5)).abs() < 1e-5);
        assert!((player.velocity[1] - (JUMP_SPEED - GRAVITY * DT)).abs() < 1e-5);
        // The top of the jump is about 0.9 m up, 0.43 s later.
        let (mut height, mut top, mut t) = (velocity[1] * DT, 0.0f32, DT);
        while height >= 0.0 {
            let v = player.accelerate(&Controls::default(), DT, 1.0);
            height += v[1] * DT;
            top = top.max(height);
            player.moved([0.0; 3], false, height, DT);
            t += DT;
        }
        assert!((top - 0.9).abs() < 0.06, "{top}");
        assert!((t - 0.86).abs() < 0.05, "{t}");
        // Landing from 90 cm is heard.
        let landing = player.moved([0.0; 3], true, 0.0, DT).unwrap();
        assert_eq!(landing.step, Step::Land);
        assert!((landing.volume - top / 1.5).abs() < 0.05);
        assert!(player.on_ground && player.velocity[1] == 0.0);
        // No jumping when it can't walk.
        player.cant_walk = true;
        player.accelerate(&jump, DT, 1.0);
        assert!(player.on_ground);
    }

    #[test]
    fn steers_a_little_in_the_air() {
        let mut player = walking();
        player.on_ground = false;
        let right = Controls {
            right: 1.0,
            ..Controls::default()
        };
        let velocity = player.accelerate(&right, 0.1, 1.0);
        assert!((player.velocity[0] - MAX_ACCELERATION * AIR_CONTROL * 0.1).abs() < 1e-4);
        assert!((player.velocity[1] + GRAVITY * 0.1).abs() < 1e-5);
        assert!((velocity[1] + GRAVITY * 0.05).abs() < 1e-5);
    }

    #[test]
    fn floats_down_in_a_no_gravity_zone() {
        let mut player = walking();
        player.on_ground = false;
        player.gravity_scale = 0.1;
        player.accelerate(&Controls::default(), 0.1, 1.0);
        assert!((player.velocity[1] + GRAVITY * 0.01).abs() < 1e-5);
    }

    #[test]
    fn flies_where_it_looks() {
        let mut player = Player::facing(0.0, 0.5);
        player.place(false);
        let forward = Controls {
            forward: 1.0,
            ..Controls::default()
        };
        run(&mut player, forward, 2.0);
        let v = player.velocity;
        assert!((length(v) - FLY_SPEED).abs() < 0.5, "{}", length(v));
        assert!((v[1] / length(v) - 0.5f32.sin()).abs() < 1e-3);
        run(
            &mut player,
            Controls {
                sprint: true,
                ..forward
            },
            5.0,
        );
        assert!(length(player.velocity) > 40.0);
        // Up and down by the keys, and stopping when they're let go.
        let mut player = Player::default();
        player.place(false);
        run(
            &mut player,
            Controls {
                up: 1.0,
                ..Controls::default()
            },
            1.0,
        );
        assert!(player.velocity[1] > 10.0);
        run(&mut player, Controls::default(), 1.0);
        assert_eq!(player.velocity, [0.0; 3]);
        // Landing ends noclip.
        player.set_noclip(true);
        assert!(player.flying && !player.collides());
        player.set_flying(false);
        assert!(!player.noclip && player.collides());
    }

    #[test]
    fn the_view_turns_with_the_mouse() {
        let mut player = Player::default();
        player.look(100.0, 0.0, 1.0);
        assert!((player.yaw.to_degrees() - 17.5).abs() < 1e-3);
        // To the right of z is x.
        assert!(player.forward()[0] > 0.0 && player.right()[2] < 0.0);
        player.look(0.0, -100.0, 2.0);
        assert!((player.pitch.to_degrees() - 35.0).abs() < 1e-3);
        assert!(player.view()[1] > 0.0);
        player.look(0.0, -10000.0, 1.0);
        assert!((player.pitch.to_degrees() - 89.9).abs() < 1e-3);
        player.update_view(75.0, DT);
        player.look(60.0, 0.0, 1.0);
        player.update_view(75.0, 0.1);
        assert!((player.angular_velocity - 105.0).abs() < 1e-2);
        player.set_dead(true);
        let yaw = player.yaw;
        player.look(100.0, 0.0, 1.0);
        assert_eq!(player.yaw, yaw);
    }

    #[test]
    fn the_recoil_turns_the_view() {
        let mut player = Player::facing(0.1, 0.2);
        player.recoil(0.05, -0.2);
        assert!((player.pitch - 0.25).abs() < 1e-6);
        assert!((player.yaw - (std::f32::consts::TAU - 0.1)).abs() < 1e-5);
        player.recoil(3.0, 0.0);
        assert!((player.pitch.to_degrees() - 89.9).abs() < 1e-3);
    }

    #[test]
    fn a_vertical_field_of_view_across_the_screen() {
        let aspect = 16.0 / 9.0;
        let across = horizontal_fov(55.0, aspect);
        assert!((across - 85.57).abs() < 0.01, "{across}");
        assert!((vertical_fov(across, aspect).to_degrees() - 55.0).abs() < 1e-3);
    }

    #[test]
    fn the_hands_have_a_narrower_view() {
        // X-Ray's 67.5 degrees up and down: the hands' are 30.4.
        let scale = hud_scale(67.5f32.to_radians());
        assert!((scale - 2.4615).abs() < 1e-3, "{scale}");
        // Zoomed in, they are drawn nearly as they are.
        assert!(hud_scale(10f32.to_radians()) < 2.24);
    }

    #[test]
    fn footsteps_fall_a_stride_apart() {
        let mut player = walking();
        let forward = Controls {
            forward: 1.0,
            ..Controls::default()
        };
        let count = |player: &mut Player, controls: Controls, seconds: f32| {
            let (mut steps, mut t) = (Vec::new(), 0.0);
            while t < seconds {
                player.accelerate(&controls, DT, 1.0);
                steps.extend(player.moved([0.0; 3], true, 0.0, DT));
                t += DT;
            }
            steps
        };
        count(&mut player, forward, 0.5);
        // 3 m/s over strides of 1.5 m: two a second.
        let walk = count(&mut player, forward, 3.0);
        assert_eq!(walk.len(), 6);
        assert!(walk.iter().all(|s| s.step == Step::Walk && s.volume == 1.0));
        let sprint = Controls {
            sprint: true,
            ..forward
        };
        count(&mut player, sprint, 0.5);
        // 5.5 m/s over 1.7 m: about three a second.
        let run = count(&mut player, sprint, 3.0);
        assert!(run.len() == 9 || run.len() == 10, "{}", run.len());
        assert!(run.iter().all(|s| s.step == Step::Run));
        // None standing still, or flying.
        assert!(count(&mut player, Controls::default(), 1.0).len() <= 1);
        player.set_flying(true);
        assert!(count(&mut player, forward, 2.0).is_empty());
    }

    #[test]
    fn water_holds_the_player_back() {
        let mut player = walking();
        player.velocity = [0.0, 0.0, 3.0];
        player.wade(0.9, DT);
        // 100 * 3 m/s * 3 m/s / 80 kg over a frame.
        let expected = 3.0 * (1.0 - 3.0 * 100.0 * DT / 80.0);
        assert!((player.velocity[2] - expected).abs() < 1e-4);
        // Deep mud stops it in a step.
        player.wade(0.0, DT);
        assert_eq!(player.velocity[2], 0.0);
    }

    #[test]
    fn what_is_walked_into_moves_off_with_the_player() {
        // A box of 10 kg at rest, walked into at 3 m/s: off at 3 x 80/90.
        let impulse = push(3.0, 0.0, 10.0);
        assert!((impulse / 10.0 - 3.0 * 80.0 / 90.0).abs() < 1e-5);
        // Something as heavy as the actor: at half the pace.
        assert!((push(3.0, 0.0, 80.0) / 80.0 - 1.5).abs() < 1e-5);
        // Already moving away as fast, or the player not moving into it:
        // nothing more.
        assert_eq!(push(3.0, 2.7, 10.0), 0.0);
        assert_eq!(push(-1.0, 0.0, 10.0), 0.0);
        // Coming back at the player, it is turned round.
        assert!(push(3.0, -1.0, 10.0) > impulse);
    }

    #[test]
    fn floors() {
        assert!(walkable([0.0, 1.0, 0.0]));
        assert!(walkable([0.6, 0.8, 0.0]));
        assert!(!walkable([0.8, 0.6, 0.0]));
        // Up a slope of 3 in 4 rising along x: the speed over the ground stays.
        let up = along_floor([2.0, 0.0, 0.0], [-0.6, 0.8, 0.0]);
        assert_eq!(up[0], 2.0);
        assert!((up[1] - 1.5).abs() < 1e-5);
        assert!((dot(up, [-0.6, 0.8, 0.0])).abs() < 1e-5);
    }

    #[test]
    fn the_view_eases_and_sinks() {
        let mut player = Player::default();
        assert_eq!(player.update_view(75.0, DT), 75.0);
        player.zoom_fov = 30.0;
        let fov = player.update_view(75.0, DT);
        assert!((fov - (75.0 - 45.0 * 12.0 * DT)).abs() < 1e-3);
        for _ in 0..120 {
            player.update_view(75.0, DT);
        }
        assert!((player.update_view(75.0, DT) - 30.0).abs() < 1e-2);
        assert_eq!(player.eye_above_middle(), EYE_ABOVE_MIDDLE);
        player.set_dead(true);
        player.update_view(75.0, 0.5);
        assert!((player.eye_above_middle() - (0.7 - 1.1)).abs() < 1e-5);
        player.update_view(75.0, 0.5);
        assert!((player.eye_above_middle() + 0.7).abs() < 1e-5);
        player.set_dead(false);
        assert_eq!(player.eye_above_middle(), EYE_ABOVE_MIDDLE);
        // The field of view was across the screen.
        let vertical = vertical_fov(90.0, 16.0 / 9.0);
        assert!((vertical.to_degrees() - 58.7155).abs() < 1e-2);
    }

    #[test]
    fn ground_is_looked_for_in_rings() {
        let spots: Vec<[f32; 2]> = ground_search().collect();
        assert_eq!(spots.len(), 57);
        assert_eq!(spots[0], [0.0, 0.0]);
        assert_eq!(spots[1], [20.0, 0.0]);
        assert!((spots[56][0].hypot(spots[56][1]) - 140.0).abs() < 1e-3);
    }
}
