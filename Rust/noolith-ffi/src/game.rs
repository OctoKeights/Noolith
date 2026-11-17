//! The player's game (`noolith_script::player::PlayerGame`) through the C
//! interface: `NoolithGame`, which outlives each level's engine, and the
//! engine's UI input. The functions that work with a level's engine take it as
//! an argument, which may be null between levels.

use crate::combat::{NoolithBallistics, NoolithHit, NoolithShot, hit_type};
use crate::script::NoolithEngine;
use crate::{Kept, NoolithEachStr, NoolithStr, each_text, guard};
use noolith_data::game::combat::{Difficulty, Hit};
use noolith_data::text::to_game_bytes;
use noolith_script::engine::Engine;
use noolith_script::player::{ActorMotion, ActorStatus, PlayerGame, ShooterMotion, WeaponFrameOut};
use std::cell::{Ref, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

/// A weapon frame's sounds (their names, NUL-terminated, and the sounds) and
/// shots, kept while the caller reads them.
type WeaponFrame = (Vec<Vec<u8>>, Vec<NoolithWeaponSound>, Vec<NoolithShot>);

/// The player's game, with what it last gave out.
pub struct NoolithGame {
    game: Rc<PlayerGame>,
    kept: Kept,
    /// The last weapon frame's sounds and shots, as handed out.
    frame: RefCell<WeaponFrame>,
}

unsafe fn game<'a>(handle: *const NoolithGame) -> Result<&'a NoolithGame, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe { handle.as_ref().ok_or_else(|| "no game".to_string()) }
}

/// Returns the engine, if one is given and isn't in use.
unsafe fn engine_of<'a>(engine: *const NoolithEngine) -> Result<Option<Ref<'a, Engine>>, String> {
    // SAFETY: the callers pass null or a live handle, as noolith.h asks.
    unsafe {
        match engine.as_ref() {
            None => Ok(None),
            Some(handle) => handle
                .engine
                .try_borrow()
                .map(Some)
                .map_err(|_| "the engine was called from inside itself".to_string()),
        }
    }
}

/// Runs `f` on the game and on the engine, if one is given.
unsafe fn with<T>(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    failed: T,
    f: impl FnOnce(&NoolithGame, Option<&Engine>) -> Result<T, String>,
) -> T {
    // SAFETY: the callers pass null or live handles, as noolith.h asks.
    unsafe {
        guard(failed, || {
            let handle = game(handle)?;
            let engine = engine_of(engine)?;
            f(handle, engine.as_deref())
        })
    }
}

/// Runs `f` on an engine that must be given.
unsafe fn with_engine<T>(
    engine: *const NoolithEngine,
    failed: T,
    f: impl FnOnce(&Engine) -> Result<T, String>,
) -> T {
    // SAFETY: the callers pass null or a live engine, as noolith.h asks.
    unsafe {
        guard(failed, || {
            let engine = engine_of(engine)?.ok_or("no engine")?;
            f(&engine)
        })
    }
}

/// Opens the player of a converted game's data folder (a UTF-8 path): its
/// configs, catalogue, hands and ballistics. There is no actor yet.
///
/// # Safety
/// Every pointer of the interface is either null or valid, as the header says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_open(data_dir: NoolithStr) -> *mut NoolithGame {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(std::ptr::null_mut(), || {
            Ok(Box::into_raw(Box::new(NoolithGame {
                game: PlayerGame::open(&data_dir.path()),
                kept: Kept::default(),
                frame: RefCell::default(),
            })))
        })
    }
}

/// # Safety
/// `game` is null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_free(game: *mut NoolithGame) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        if !game.is_null() {
            guard((), || {
                drop(Box::from_raw(game));
                Ok(())
            });
        }
    }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_has_actor(handle: *const NoolithGame) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            Ok(g.game.has_actor())
        })
    }
}

/// Makes a new game's actor and clears the levels' items. The actor is handed
/// to the engine if one is given.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_new_actor(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            g.game.new_game_actor(e.map(|e| &**e));
            Ok(true)
        })
    }
}

/// Hands the actor to the engine, making one for a new game if there is none.
/// Please call it when a level's engine is made.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_attach(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            g.game.actor_for(e.map(|e| &**e));
            Ok(true)
        })
    }
}

/// Reads a saved actor (its JSON) over a new game's. Returns false if it didn't
/// read.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_set_actor_json(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    json: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            Ok(g.game.set_actor_json(e.map(|e| &**e), &json.game()))
        })
    }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_actor_json(handle: *const NoolithGame) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), NoolithStr::EMPTY, |g, _| {
            Ok(g.kept.keep([&g.game.actor_json()])[0])
        })
    }
}

/// How the player moves this frame.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithActorMotion {
    pub moving: bool,
    pub running: bool,
    pub sprinting: bool,
    pub jumped: bool,
}

/// Updates the actor for a frame: where the player is, which way they face
/// (X-Ray's heading in radians, atan2(x, z) of the forward direction) and how
/// they move.
///
/// # Safety
/// As [`noolith_game_open`]; `position` points at three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_update_actor(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    delta_seconds: f32,
    position: *const f32,
    heading: f32,
    motion: *const NoolithActorMotion,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            let position = *position.cast::<[f32; 3]>().as_ref().ok_or("no position")?;
            let m = motion.as_ref().copied().unwrap_or(NoolithActorMotion {
                moving: false,
                running: false,
                sprinting: false,
                jumped: false,
            });
            g.game.update_actor(
                e.map(|e| &**e),
                delta_seconds,
                position,
                heading,
                ActorMotion {
                    moving: m.moving,
                    running: m.running,
                    sprinting: m.sprinting,
                    jumped: m.jumped,
                },
            );
            Ok(true)
        })
    }
}

/// The shooter as the weapon's dispersion sees it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoolithShooter {
    /// In metres a second.
    pub velocity: f32,
    /// In radians a second.
    pub angular_velocity: f32,
    pub crouch: bool,
    pub accelerated: bool,
}

/// A sound the weapon makes.
#[repr(C)]
pub struct NoolithWeaponSound {
    pub file: NoolithStr,
    pub volume: f32,
    pub delay: f32,
}

/// What the weapon did this frame. The arrays and text live in the game until
/// its next `update_weapon`.
#[repr(C)]
pub struct NoolithWeaponFrame {
    pub sounds: *const NoolithWeaponSound,
    pub sound_count: usize,
    pub shots: *const NoolithShot,
    pub shot_count: usize,
    /// True if a shot was fired (not a knife's blow), for the flash, smoke and
    /// shell below.
    pub shot: bool,
    pub flame_particles: NoolithStr,
    pub smoke_particles: NoolithStr,
    pub shell_particles: NoolithStr,
    pub light: bool,
    pub light_color: [f32; 3],
    pub light_range: f32,
    pub light_time: f32,
    /// How far the recoil turned the view this frame, in radians.
    pub recoil_pitch: f32,
    pub recoil_yaw: f32,
    pub zoomed: bool,
    /// The field of view in degrees when zoomed (0 for none).
    pub zoom_fov: f32,
    /// True when the scope's picture covers the screen, so the hands aren't drawn.
    pub scope_shown: bool,
}

/// Updates the weapon for a frame. `view_fov` is the view's field of view in
/// degrees, for the crosshair (0 if unknown).
///
/// # Safety
/// As [`noolith_game_open`]; `eye` and `direction` point at three floats; `out`
/// may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_update_weapon(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    delta_seconds: f32,
    eye: *const f32,
    direction: *const f32,
    shooter: *const NoolithShooter,
    view_fov: f32,
    out: *mut NoolithWeaponFrame,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            let eye = *eye.cast::<[f32; 3]>().as_ref().ok_or("no eye")?;
            let direction = *direction
                .cast::<[f32; 3]>()
                .as_ref()
                .ok_or("no direction")?;
            let s = shooter.as_ref().copied().unwrap_or(NoolithShooter {
                velocity: 0.0,
                angular_velocity: 0.0,
                crouch: false,
                accelerated: false,
            });
            let frame: WeaponFrameOut = g.game.update_weapon(
                e.map(|e| &**e),
                delta_seconds,
                eye,
                direction,
                ShooterMotion {
                    velocity: s.velocity,
                    angular_velocity: s.angular_velocity,
                    crouch: s.crouch,
                    accelerated: s.accelerated,
                },
                view_fov,
            );
            let mut kept = g.frame.borrow_mut();
            let (texts, sounds, shots) = &mut *kept;
            texts.clear();
            texts.extend([
                to_game_bytes(&frame.flame_particles),
                to_game_bytes(&frame.smoke_particles),
                to_game_bytes(&frame.shell_particles),
            ]);
            texts.extend(frame.sounds.iter().map(|s| to_game_bytes(&s.file)));
            sounds.clear();
            sounds.extend(
                frame
                    .sounds
                    .iter()
                    .enumerate()
                    .map(|(i, s)| NoolithWeaponSound {
                        file: NoolithStr::of(&texts[3 + i]),
                        volume: s.volume,
                        delay: s.delay,
                    }),
            );
            shots.clear();
            shots.extend(frame.shots.iter().map(|s| NoolithShot {
                origin: s.origin,
                direction: s.direction,
                speed: s.speed,
                power: s.power,
                impulse: s.impulse,
                max_distance: s.max_distance,
                armor_piercing: s.armor_piercing,
                pierce: s.pierce,
                air_resistance: s.air_resistance,
                kind: s.kind as i32,
                tracer: s.tracer,
                ricochet: s.ricochet,
                explosive: s.explosive,
                magnetic_beam: s.magnetic_beam,
                aim_bullet: s.aim_bullet,
                wallmark_size: s.wallmark_size,
                tracer_color: s.tracer_color,
                shot_number: s.shot_number,
                who: s.who,
                weapon: s.weapon,
            }));
            if let Some(out) = out.as_mut() {
                *out = NoolithWeaponFrame {
                    sounds: sounds.as_ptr(),
                    sound_count: sounds.len(),
                    shots: shots.as_ptr(),
                    shot_count: shots.len(),
                    shot: frame.shot,
                    flame_particles: NoolithStr::of(&texts[0]),
                    smoke_particles: NoolithStr::of(&texts[1]),
                    shell_particles: NoolithStr::of(&texts[2]),
                    light: frame.light,
                    light_color: frame.light_color,
                    light_range: frame.light_range,
                    light_time: frame.light_time,
                    recoil_pitch: frame.recoil_pitch,
                    recoil_yaw: frame.recoil_yaw,
                    zoomed: frame.zoomed,
                    zoom_fov: frame.zoom_fov,
                    scope_shown: frame.scope_shown,
                };
            }
            Ok(true)
        })
    }
}

/// Lets go of the fire key.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_release_weapon(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, (), |g, e| {
            g.game.release_weapon(e.map(|e| &**e));
            Ok(())
        })
    }
}

/// The player's condition.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NoolithActorStatus {
    pub health: f32,
    pub power: f32,
    pub radiation: f32,
    pub weight: f32,
    pub max_weight: f32,
    pub cant_walk: bool,
    pub cant_sprint: bool,
    pub dead: bool,
}

fn status(s: ActorStatus) -> NoolithActorStatus {
    NoolithActorStatus {
        health: s.health,
        power: s.power,
        radiation: s.radiation,
        weight: s.weight,
        max_weight: s.max_weight,
        cant_walk: s.cant_walk,
        cant_sprint: s.cant_sprint,
        dead: s.dead,
    }
}

/// # Safety
/// As [`noolith_game_open`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_actor_status(
    handle: *const NoolithGame,
    out: *mut NoolithActorStatus,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            if let Some(out) = out.as_mut() {
                *out = status(g.game.actor_status());
            }
            Ok(true)
        })
    }
}

/// Applies a hit to the player and writes their condition after it into `out`.
///
/// # Safety
/// As [`noolith_game_open`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_hit_actor(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    hit: *const NoolithHit,
    out: *mut NoolithActorStatus,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            let h = hit.as_ref().ok_or("no hit")?;
            let hit = Hit {
                kind: hit_type(h.kind),
                power: h.power,
                impulse: h.impulse,
                armor_piercing: h.armor_piercing,
                bone: h.bone.game(),
                direction: h.direction,
                who: h.who,
                weapon: h.weapon,
                aim_bullet: h.aim_bullet,
                add_wound: h.add_wound,
            };
            let after = g.game.hit_actor(e.map(|e| &**e), &hit);
            if let Some(out) = out.as_mut() {
                *out = status(after);
            }
            Ok(true)
        })
    }
}

/// Returns how likely a shot at the player is to hit (1 with no actor).
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_hit_probability(handle: *const NoolithGame) -> f32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), 1.0, |g, _| {
            Ok(g.game.hit_probability())
        })
    }
}

/// Sets the game's difficulty: 0 novice, 1 stalker, 2 veteran, 3 master.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_set_difficulty(handle: *const NoolithGame, difficulty: i32) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), (), |g, _| {
            g.game.set_difficulty(match difficulty {
                0 => Difficulty::Novice,
                2 => Difficulty::Veteran,
                3 => Difficulty::Master,
                _ => Difficulty::Stalker,
            });
            Ok(())
        })
    }
}

/// # Safety
/// As [`noolith_game_open`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_ballistics(
    handle: *const NoolithGame,
    out: *mut NoolithBallistics,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            let b = g.game.ballistics();
            if let Some(out) = out.as_mut() {
                *out = NoolithBallistics {
                    gravity: b.gravity,
                    air_resistance_k: b.air_resistance_k,
                    min_bullet_speed: b.min_bullet_speed,
                    collision_energy_min: b.collision_energy_min,
                    collision_energy_max: b.collision_energy_max,
                    hit_probability_max_dist: b.hit_probability_max_dist,
                    tracer_width: b.tracer_width,
                    tracer_length_max: b.tracer_length_max,
                    tracer_length_min: b.tracer_length_min,
                    time_factor: b.time_factor,
                    shadow_of_chernobyl: b.shadow_of_chernobyl,
                };
            }
            Ok(true)
        })
    }
}

/// Returns the game's system.ltx with the item configs, as a copy in its own
/// handle.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_system_ini(
    handle: *const NoolithGame,
) -> *mut crate::ini::NoolithIni {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), std::ptr::null_mut(), |g, _| {
            Ok(crate::ini::NoolithIni::new((**g.game.system_ini()).clone()))
        })
    }
}

/// Returns true if the hands may show the weapon, that is, if the scripts
/// haven't hidden or blocked it. True with no engine.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_weapon_shown(engine: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(true, || {
            let engine = engine_of(engine)?;
            Ok(PlayerGame::weapon_shown(engine.as_deref().map(|e| &**e)))
        })
    }
}

/// Turns the game's UI on (the actor handed to it) or off (its dialogs closed).
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_set_ui_active(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    active: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            let e = e.ok_or("no engine")?;
            g.game.set_game_ui_active(e, active);
            Ok(true)
        })
    }
}

/// Handles a game key while a level is played: the inventory, the PDA and the
/// weapon's keys. Returns true if it was taken.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_key(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    dik: i32,
    down: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            Ok(e.is_some_and(|e| g.game.game_ui_key(e, dik, down)))
        })
    }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_game_dialog_open(engine: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(PlayerGame::is_game_dialog_open(e))) }
}

/// Closes the inventory and the PDA.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_close_game_dialogs(engine: *const NoolithEngine) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with_engine(engine, (), |e| {
            PlayerGame::close_game_dialogs(e);
            Ok(())
        })
    }
}

pub type NoolithEachId = Option<unsafe extern "C" fn(user: *mut c_void, id: u32)>;

/// Gives the world items thrown out of the inventory since the last call, for
/// the front end to place. Returns how many.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_take_dropped(
    handle: *const NoolithGame,
    each: NoolithEachId,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), 0, |g, _| {
            let dropped = g.game.take_dropped();
            if let Some(each) = each {
                for id in &dropped {
                    each(user, *id);
                }
            }
            Ok(dropped.len())
        })
    }
}

/// Sets the level whose items are lying about, such as "zaton".
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_set_world_level(
    handle: *const NoolithGame,
    level: NoolithStr,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), (), |g, _| {
            g.game.set_world_level(&level.game());
            Ok(())
        })
    }
}

pub type NoolithVisible = Option<unsafe extern "C" fn(user: *mut c_void, id: u32) -> bool>;

/// Returns the item the player could pick up now (0 for none), among those
/// `visible` says can be seen (null for all). The HUD's pick-up icon follows
/// it.
///
/// # Safety
/// As [`noolith_game_open`]; `feet`, `eye` and `direction` point at three
/// floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_update_pickup(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    feet: *const f32,
    eye: *const f32,
    direction: *const f32,
    visible: NoolithVisible,
    user: *mut c_void,
) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, 0, |g, e| {
            let three = |p: *const f32| p.cast::<[f32; 3]>().as_ref().copied().ok_or("no position");
            let (feet, eye, direction) = (three(feet)?, three(eye)?, three(direction)?);
            let seen = |id: u32| visible.is_none_or(|v| v(user, id));
            Ok(g.game
                .update_pickup(e.map(|e| &**e), feet, eye, direction, &seen))
        })
    }
}

/// Returns true if the use key was pressed in the game's UI since it was last
/// taken.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_peek_use_request(handle: *const NoolithGame) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            Ok(g.game.peek_use_request())
        })
    }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_take_use_request(handle: *const NoolithGame) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            Ok(g.game.take_use_request())
        })
    }
}

/// Shows the HUD's tip for what the player looks at (65535 for nothing), or
/// else the pick-up's.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_show_use_tip(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    looked_at: u16,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, (), |g, e| {
            if let Some(e) = e {
                g.game.show_use_tip(e, looked_at);
            }
            Ok(())
        })
    }
}

/// Moves a world item into the player's things. Returns false if it can't be
/// taken.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_pick_up(
    handle: *const NoolithGame,
    engine: *const NoolithEngine,
    id: u32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, engine, false, |g, e| {
            Ok(g.game.pick_up(e.map(|e| &**e), id))
        })
    }
}

/// Gives the levels' items as saved.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_json(handle: *const NoolithGame) -> NoolithStr {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), NoolithStr::EMPTY, |g, _| {
            Ok(g.kept.keep([&g.game.world_json()])[0])
        })
    }
}

/// Reads the levels' items from a save (empty for none). Returns false if it
/// didn't read.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_set_world_json(
    handle: *const NoolithGame,
    json: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            Ok(g.game.set_world_json(&json.game()))
        })
    }
}

// ---- The engine's talks, the main menu, and the UI's frame and input ----

/// Starts a talk with a person, as the use key does. Returns false if they
/// won't talk.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start_talk(engine: *const NoolithEngine, id: u16) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.start_talk(id))) }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_is_talking(engine: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.talk_active())) }
}

/// Starts searching a body or a box, as the use key does. Returns false if
/// there's nothing to search.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_start_search(
    engine: *const NoolithEngine,
    id: u16,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.start_search(id))) }
}

/// Brings the main menu up or down. Returns false if it can't be shown.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_show_main_menu(
    engine: *const NoolithEngine,
    show: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.activate_main_menu(show))) }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_is_main_menu_active(engine: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.is_main_menu_active())) }
}

/// Runs the UI's frame (the windows' update, the sequences and the HUD) at the
/// UI's clock.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_frame(engine: *const NoolithEngine, time_ms: u32) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with_engine(engine, (), |e| {
            e.ui_frame(time_ms);
            Ok(())
        })
    }
}

/// Passes on the UI's input: to the main menu when it is up, otherwise to the
/// game's dialogs. Returns true if it was taken.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_mouse_move(
    engine: *const NoolithEngine,
    x: f32,
    y: f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_mouse_move(x, y))) }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_mouse_button(
    engine: *const NoolithEngine,
    button: i32,
    down: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_mouse_button(button, down))) }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_mouse_wheel(
    engine: *const NoolithEngine,
    delta: f32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_mouse_wheel(delta))) }
}

/// Passes on a key (by its DirectInput code) going down or up. A sequence that
/// is playing sees it first.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_key(
    engine: *const NoolithEngine,
    dik: i32,
    down: bool,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_key(dik, down))) }
}

/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_key_hold(
    engine: *const NoolithEngine,
    dik: i32,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_key_hold(dik))) }
}

/// Passes on typed text (UTF-8).
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_text_input(
    engine: *const NoolithEngine,
    text: NoolithStr,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with_engine(engine, false, |e| {
            Ok(e.ui_text_input(&String::from_utf8_lossy(text.bytes())))
        })
    }
}

/// Returns true if the UI wants the mouse cursor: the main menu, or a game
/// dialog, is open.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_ui_needs_cursor(engine: *const NoolithEngine) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, false, |e| Ok(e.ui_needs_cursor())) }
}

/// Gives each track of the main menu's music to `each`, and sets `random` if
/// they play in a random order. Returns how many.
///
/// # Safety
/// As [`noolith_game_open`]; `random` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_menu_music(
    engine: *const NoolithEngine,
    each: NoolithEachStr,
    user: *mut c_void,
    random: *mut bool,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with_engine(engine, 0, |e| {
            let (tracks, shuffled) = e.menu_music();
            for t in &tracks {
                each_text(each, user, t);
            }
            if let Some(random) = random.as_mut() {
                *random = shuffled;
            }
            Ok(tracks.len())
        })
    }
}

/// Returns X-Ray's game time now (`game.get_game_time()`), in ms.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_engine_game_time(engine: *const NoolithEngine) -> u64 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe { with_engine(engine, 0, |e| Ok(e.host().game_time())) }
}

/// Returns a key's DirectInput code by its name ("kESCAPE", "kMOUSE1"), or 0 if
/// there is none.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_key_from_name(name: NoolithStr) -> i32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        guard(0, || {
            Ok(noolith_data::ui::input::key_code_from_name(&name.game()))
        })
    }
}

// ---- The hands: the player's HUD (`game::PlayerHud`) ----

/// Where the hands and the item sit for a screen shape, in X-Ray metres (x
/// right, y up, z forward) with heading, pitch and bank in degrees.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NoolithHudMeasures {
    pub hands_position: [f32; 3],
    pub hands_orientation: [f32; 3],
    pub item_position: [f32; 3],
    pub item_orientation: [f32; 3],
}

/// The hands as the front end draws them this frame.
#[repr(C)]
pub struct NoolithHands {
    /// True if something is in the hands. Otherwise nothing is drawn.
    pub visible: bool,
    /// One of `NOOLITH_HANDS_*`.
    pub state: i32,
    /// The motion playing (its name in the models), and a serial that changes with
    /// each new one.
    pub motion: NoolithStr,
    pub motion_serial: i32,
    pub motion_loops: bool,
    /// The hands model of `[actor_hud]`, as a game path without an extension.
    pub hands_visual: NoolithStr,
    /// True if an item is shown, with its hud section and model below.
    pub has_item: bool,
    pub section: NoolithStr,
    pub visual: NoolithStr,
    /// True for Shadow of Chernobyl's models with the hands inside.
    pub monolithic: bool,
    /// The hands' bone that the item hangs on (empty for none).
    pub anchor: NoolithStr,
    pub fire_bone: NoolithStr,
    pub fire_point: [f32; 3],
    pub shell_bone: NoolithStr,
    pub shell_point: [f32; 3],
    /// For 4:3, then 16:9.
    pub measures: [NoolithHudMeasures; 2],
}

fn measures(m: &noolith_data::game::player_hud::HudMeasures) -> NoolithHudMeasures {
    NoolithHudMeasures {
        hands_position: m.hands_position,
        hands_orientation: m.hands_orientation,
        item_position: m.item_position,
        item_orientation: m.item_orientation,
    }
}

/// Gives the hands as they are now. The text lives in the game until its next
/// call that gives text.
///
/// # Safety
/// As [`noolith_game_open`]; `out` may be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_hands(
    handle: *const NoolithGame,
    out: *mut NoolithHands,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            let hud = g.game.hud().borrow();
            let current = hud.current().cloned();
            let anchor = current
                .as_ref()
                .and_then(|c| usize::try_from(c.attach_place).ok())
                .and_then(|i| hud.anchors().get(i).cloned())
                .unwrap_or_default();
            let (section, visual, fire_bone, shell_bone) =
                current.as_ref().map_or_else(Default::default, |c| {
                    (
                        c.section.clone(),
                        c.visual.clone(),
                        c.fire_bone.clone(),
                        c.shell_bone.clone(),
                    )
                });
            let [
                motion,
                hands,
                section,
                visual,
                anchor,
                fire_bone,
                shell_bone,
            ] = g.kept.keep([
                hud.motion(),
                hud.hands_visual(),
                &section,
                &visual,
                &anchor,
                &fire_bone,
                &shell_bone,
            ]);
            if let Some(out) = out.as_mut() {
                *out = NoolithHands {
                    visible: hud.visible(),
                    state: hud.state() as i32,
                    motion,
                    motion_serial: hud.motion_serial(),
                    motion_loops: hud.motion_loops(),
                    hands_visual: hands,
                    has_item: current.is_some(),
                    section,
                    visual,
                    monolithic: current.as_ref().is_some_and(|c| c.monolithic),
                    anchor,
                    fire_bone,
                    fire_point: current.as_ref().map_or([0.0; 3], |c| c.fire_point),
                    shell_bone,
                    shell_point: current.as_ref().map_or([0.0; 3], |c| c.shell_point),
                    measures: current
                        .as_ref()
                        .map_or([NoolithHudMeasures::default(); 2], |c| {
                            [measures(&c.measures[0]), measures(&c.measures[1])]
                        }),
                };
            }
            Ok(true)
        })
    }
}

/// Tells the game the front end started the hands' motion, and how long it runs
/// in seconds. 0 means the model has no such motion, so it ends at once.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_hands_motion_length(
    handle: *const NoolithGame,
    seconds: f32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), (), |g, _| {
            g.game.hud().borrow_mut().set_motion_length(seconds);
            Ok(())
        })
    }
}

// ---- The items lying in the levels (`game::World`) ----

/// An item lying in the level.
#[repr(C)]
pub struct NoolithWorldItem {
    pub id: u32,
    pub section: NoolithStr,
    /// In X-Ray space.
    pub position: [f32; 3],
    pub condition: f32,
    /// An ammo box's rounds or a weapon's magazine (-1 for what the section has).
    pub ammo: i32,
    pub ammo_type: i32,
    /// The portions of food and medicine (-1 for what the section has).
    pub portions: i32,
    /// "zaton:1234" for one of level.spawn's items. Empty for one thrown out.
    pub spawn_key: NoolithStr,
}

pub type NoolithEachWorldItem =
    Option<unsafe extern "C" fn(user: *mut c_void, item: *const NoolithWorldItem)>;

unsafe fn give_item(
    w: &noolith_data::game::world::WorldItem,
    each: unsafe extern "C" fn(*mut c_void, *const NoolithWorldItem),
    user: *mut c_void,
) {
    // SAFETY: the callers pass the host's own function and its `user`.
    unsafe {
        let (section, key) = (to_game_bytes(&w.section), to_game_bytes(&w.spawn_key));
        let item = NoolithWorldItem {
            id: w.id,
            section: NoolithStr::of(&section),
            position: w.position,
            condition: w.condition,
            ammo: w.ammo,
            ammo_type: w.ammo_type,
            portions: w.portions,
            spawn_key: NoolithStr::of(&key),
        };
        each(user, &item);
    }
}

/// Gives each item now lying in the world's level to `each`. Returns how many.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_items(
    handle: *const NoolithGame,
    each: NoolithEachWorldItem,
    user: *mut c_void,
) -> usize {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), 0, |g, _| {
            let world = g.game.world().borrow();
            if let Some(each) = each {
                for w in world.items() {
                    give_item(w, each, user);
                }
            }
            Ok(world.items().len())
        })
    }
}

/// Gives one item by its id to `each`. Returns false if there is none.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_item(
    handle: *const NoolithGame,
    id: u32,
    each: NoolithEachWorldItem,
    user: *mut c_void,
) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            let world = g.game.world().borrow();
            let Some(w) = world.find(id) else {
                return Ok(false);
            };
            if let Some(each) = each {
                give_item(w, each, user);
            }
            Ok(true)
        })
    }
}

/// Adds one of the level's own items (from its spawn, with the key
/// "level:number"). Returns its id, or 0 if it was taken before.
///
/// # Safety
/// As [`noolith_game_open`]; `position` points at three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_add_spawned(
    handle: *const NoolithGame,
    section: NoolithStr,
    spawn_key: NoolithStr,
    position: *const f32,
) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), 0, |g, _| {
            let position = *position.cast::<[f32; 3]>().as_ref().ok_or("no position")?;
            let item = noolith_data::game::world::WorldItem {
                section: section.game(),
                spawn_key: spawn_key.game(),
                position,
                ..Default::default()
            };
            Ok(g.game.world().borrow_mut().add_spawned(&item))
        })
    }
}

/// Puts a new item into the level, thrown out by something other than the
/// inventory. Returns its id.
///
/// # Safety
/// As [`noolith_game_open`]; `position` points at three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_add_new(
    handle: *const NoolithGame,
    section: NoolithStr,
    position: *const f32,
) -> u32 {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), 0, |g, _| {
            let position = position.cast::<[f32; 3]>().as_ref().ok_or("no position")?;
            Ok(g.game
                .world()
                .borrow_mut()
                .add_new(&section.game(), position))
        })
    }
}

/// Removes an item from the level (taken, or not shown). Returns false if there
/// was none.
///
/// # Safety
/// As [`noolith_game_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_take(handle: *const NoolithGame, id: u32) -> bool {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), false, |g, _| {
            Ok(g.game.world().borrow_mut().take(id))
        })
    }
}

/// Moves an item to where it lies now, after it fell, rolled or was pushed.
///
/// # Safety
/// As [`noolith_game_open`]; `position` points at three floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn noolith_game_world_move(
    handle: *const NoolithGame,
    id: u32,
    position: *const f32,
) {
    // SAFETY: the callers keep to the `# Safety` section above.
    unsafe {
        with(handle, std::ptr::null(), (), |g, _| {
            let position = position.cast::<[f32; 3]>().as_ref().ok_or("no position")?;
            g.game.world().borrow_mut().move_item(id, position);
            Ok(())
        })
    }
}
