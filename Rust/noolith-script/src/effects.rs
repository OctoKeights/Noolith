//! The scripts' world sounds and particle effects, the port of
//! `ScriptEffects.cpp` (OpenXRay xrGame: script_sound.cpp's `CScriptSound` and
//! script_particles.cpp's `CScriptParticles`). `sound_object` and
//! `particles_object` keep what the scripts set and have the host play it,
//! answering for it by the host's handle. As in X-Ray, a script object that
//! goes takes its sound or effect with it.

use crate::engine::{Host, SoundPlay};
use crate::engine_class::ScriptClass;
use crate::exports::{QUIET, quiet};
use crate::exports_objects::ObjectHandle;
use crate::math::Fvector;
use crate::state::{Lua, Stack};
use noolith_data::cpp::f64_to_int;
use std::rc::Rc;

// `ref_sound`'s play flags (`sound_object.looped`, `s2d` and `s3d`).
const SOUND_LOOPED: i32 = 1;
const SOUND_2D: i32 = 2;

/// `sound_object` (`CScriptSound`).
pub struct SoundObject {
    /// None in a state with no engine.
    host: Option<Rc<dyn Host>>,
    play: SoundPlay,
    handle: u32,
}

impl ScriptClass for SoundObject {}

impl Drop for SoundObject {
    /// `~CScriptSound`: the sound stops with its script object.
    fn drop(&mut self) {
        self.end(false);
    }
}

fn place(to: &mut SoundPlay, position: Fvector) {
    to.position = [position.x, position.y, position.z];
}

impl SoundObject {
    fn start(
        &mut self,
        object_position: Option<Fvector>,
        position: Option<Fvector>,
        delay: f32,
        flags: i32,
    ) {
        let Some(host) = self.host.clone() else {
            return;
        };
        // `ref_sound::play` starts it over.
        self.end(false);
        self.play.looped = flags & SOUND_LOOPED != 0;
        self.play.positioned = flags & SOUND_2D == 0;
        self.play.delay = delay;
        if let Some(position) = position {
            place(&mut self.play, position);
        } else if let Some(position) = object_position.filter(|_| self.play.positioned) {
            place(&mut self.play, position);
        }
        self.handle = host.start_sound(&self.play);
    }

    fn end(&mut self, deferred: bool) {
        if let Some(host) = self.host.as_ref().filter(|_| self.handle != 0) {
            host.stop_sound(self.handle, deferred);
        }
        self.handle = 0;
    }

    fn changed(&self) {
        if let Some(host) = self.host.as_ref().filter(|_| self.handle != 0) {
            host.update_sound(self.handle, &self.play);
        }
    }
}

/// `particles_object` (`CScriptParticles`).
pub struct ParticlesObject {
    host: Option<Rc<dyn Host>>,
    effect: String,
    position: Fvector,
    handle: u32,
}

impl ScriptClass for ParticlesObject {}

impl Drop for ParticlesObject {
    /// `~CScriptParticles`: the effect goes with its script object.
    fn drop(&mut self) {
        if let Some(host) = self.host.as_ref().filter(|_| self.handle != 0) {
            host.remove_particles(self.handle);
        }
    }
}

impl ParticlesObject {
    fn start(&mut self) {
        let Some(host) = self.host.clone() else {
            return;
        };
        // `CParticlesObject::Play` starts it over, and what's out already lives on.
        self.end(true);
        self.handle = host.start_particles(
            &self.effect,
            [self.position.x, self.position.y, self.position.z],
        );
    }

    fn end(&mut self, deferred: bool) {
        if let Some(host) = self.host.as_ref().filter(|_| self.handle != 0) {
            host.stop_particles(self.handle, deferred);
        }
        self.handle = 0;
    }
}

fn q<T>(_: T) -> String {
    QUIET.to_string()
}

/// Returns where the object at `index` is, if it is one of the level's.
fn position_of(stack: &Stack, index: i32) -> Option<Fvector> {
    stack
        .with(index, |h: &ObjectHandle| {
            h.0.try_borrow().ok().map(|object| object.position())
        })
        .ok()
        .flatten()
}

fn number(stack: &mut Stack, value: f64) -> Result<i32, String> {
    stack.push_number(value);
    Ok(1)
}

macro_rules! f {
    ($body:expr_2021) => {
        |s: &mut Stack| -> Result<i32, String> {
            let body: fn(&mut Stack) -> Result<i32, String> = $body;
            quiet(body(s))
        }
    };
}

/// A property of the sound's that the host is told of when it changes.
macro_rules! sound_property {
    ($class:expr_2021, $name:literal, $field:ident) => {
        $class.property(
            $name,
            f!(|s| {
                let v = s.with(1, |o: &SoundObject| o.play.$field).map_err(q)?;
                number(s, f64::from(v))
            }),
            Some(f!(|s| {
                let value = s.number_lenient(2) as f32;
                s.with_mut(1, |o: &mut SoundObject| {
                    o.play.$field = value;
                    o.changed();
                })
                .map_err(q)?;
                Ok(0)
            })),
        )
    };
}

/// Registers `sound_object` and `particles_object` (`ExportEffects`).
pub fn register_effects(lua: &mut Lua) -> Result<(), String> {
    let sound = lua
        .class::<SoundObject>("sound_object")
        .constant("looped", f64::from(SOUND_LOOPED))
        .constant("s2d", f64::from(SOUND_2D))
        .constant("s3d", 0.0)
        // `(name[, type])`: in X-Ray, the type (`ESoundTypes`: `st_Effect`, ...) only
        // sorts it for the AI's hearing.
        .constructor(|s| {
            Ok(SoundObject {
                host: s.core().map(|core| core.host_shared()),
                play: SoundPlay {
                    name: s.string_lenient(2),
                    ..SoundPlay::default()
                },
                handle: 0,
            })
        });
    let sound = sound_property!(sound, "volume", volume);
    let sound = sound_property!(sound, "frequency", frequency);
    let sound = sound_property!(sound, "min_distance", min_distance);
    let sound = sound_property!(sound, "max_distance", max_distance);
    sound
        // `play(object[, delay[, flags]])`: where the object is, unless 2D.
        .function(
            "play",
            f!(|s| {
                let (at, delay, flags) = (
                    position_of(s, 2),
                    s.number_lenient(3) as f32,
                    f64_to_int(s.number_lenient(4)),
                );
                s.with_mut(1, |o: &mut SoundObject| o.start(at, None, delay, flags))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        // `play_at_pos(object, position[, delay[, flags]])`.
        .function(
            "play_at_pos",
            f!(|s| {
                let position = s.get::<Fvector>(3).map_err(q)?;
                let (at, delay, flags) = (
                    position_of(s, 2),
                    s.number_lenient(4) as f32,
                    f64_to_int(s.number_lenient(5)),
                );
                s.with_mut(1, |o: &mut SoundObject| {
                    o.start(at, Some(position), delay, flags)
                })
                .map_err(q)?;
                Ok(0)
            }),
        )
        // `play_no_feedback(object, flags, delay, position, volume)`: a copy that plays
        // on by itself.
        .function(
            "play_no_feedback",
            f!(|s| {
                let position = s.get::<Fvector>(5).map_err(q)?;
                let (flags, delay, volume) = (
                    f64_to_int(s.number_lenient(3)),
                    s.number_lenient(4) as f32,
                    s.number_lenient(6) as f32,
                );
                let started = s
                    .with(1, |o: &SoundObject| {
                        o.host.clone().map(|host| (host, o.play.clone()))
                    })
                    .map_err(q)?;
                if let Some((host, mut once)) = started {
                    once.looped = false;
                    once.delay = delay;
                    once.volume = volume;
                    once.positioned = flags & SOUND_2D == 0;
                    place(&mut once, position);
                    host.start_sound(&once);
                }
                Ok(0)
            }),
        )
        .function(
            "stop",
            f!(|s| {
                s.with_mut(1, |o: &mut SoundObject| o.end(false))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "stop_deffered",
            f!(|s| {
                s.with_mut(1, |o: &mut SoundObject| o.end(true))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "playing",
            f!(|s| {
                let playing = s
                    .with(1, |o: &SoundObject| {
                        o.handle != 0
                            && o.host
                                .as_ref()
                                .is_some_and(|host| host.sound_playing(o.handle))
                    })
                    .map_err(q)?;
                s.push_bool(playing);
                Ok(1)
            }),
        )
        // `length()`: milliseconds, the tails' included.
        .function(
            "length",
            f!(|s| {
                let length = s
                    .with(1, |o: &SoundObject| {
                        o.host.as_ref().map_or(0, |host| {
                            o.play
                                .tails
                                .iter()
                                .fold(host.sound_length(&o.play.name), |total, tail| {
                                    total.wrapping_add(host.sound_length(tail))
                                })
                        })
                    })
                    .map_err(q)?;
                number(s, f64::from(length))
            }),
        )
        .function(
            "attach_tail",
            f!(|s| {
                let name = s.string_lenient(2);
                if !name.is_empty() {
                    s.with_mut(1, |o: &mut SoundObject| o.play.tails.push(name))
                        .map_err(q)?;
                }
                Ok(0)
            }),
        )
        .function(
            "get_position",
            f!(|s| {
                let p = s.with(1, |o: &SoundObject| o.play.position).map_err(q)?;
                s.push_object(Fvector::new(p[0], p[1], p[2]))?;
                Ok(1)
            }),
        )
        .function(
            "set_position",
            f!(|s| {
                let position = s.get::<Fvector>(2).map_err(q)?;
                s.with_mut(1, |o: &mut SoundObject| {
                    place(&mut o.play, position);
                    o.changed();
                })
                .map_err(q)?;
                Ok(0)
            }),
        )
        .register()?;

    lua.class::<ParticlesObject>("particles_object")
        .constructor(|s| {
            Ok(ParticlesObject {
                host: s.core().map(|core| core.host_shared()),
                effect: s.string_lenient(2),
                position: Fvector::default(),
                handle: 0,
            })
        })
        // `play()`: where it was put last (`move_to`, `play_at_pos`). `play_at_pos`:
        // there.
        .function(
            "play",
            f!(|s| {
                s.with_mut(1, ParticlesObject::start).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "play_at_pos",
            f!(|s| {
                let at = s.get::<Fvector>(2).map_err(q)?;
                s.with_mut(1, |o: &mut ParticlesObject| {
                    o.position = at;
                    o.start();
                })
                .map_err(q)?;
                Ok(0)
            }),
        )
        // `move_to(position, velocity)`: the effect follows, and its velocity comes
        // from the move.
        .function(
            "move_to",
            f!(|s| {
                let at = s.get::<Fvector>(2).map_err(q)?;
                s.get::<Fvector>(3).map_err(q)?;
                s.with_mut(1, |o: &mut ParticlesObject| {
                    o.position = at;
                    if let Some(host) = o.host.as_ref().filter(|_| o.handle != 0) {
                        host.move_particles(o.handle, [at.x, at.y, at.z]);
                    }
                })
                .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "stop",
            f!(|s| {
                s.with_mut(1, |o: &mut ParticlesObject| o.end(false))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "stop_deffered",
            f!(|s| {
                s.with_mut(1, |o: &mut ParticlesObject| o.end(true))
                    .map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "playing",
            f!(|s| {
                let playing = s
                    .with(1, |o: &ParticlesObject| {
                        o.handle != 0
                            && o.host
                                .as_ref()
                                .is_some_and(|host| host.particles_playing(o.handle))
                    })
                    .map_err(q)?;
                s.push_bool(playing);
                Ok(1)
            }),
        )
        .function(
            "looped",
            f!(|s| {
                let looped = s
                    .with(1, |o: &ParticlesObject| {
                        o.host
                            .as_ref()
                            .is_some_and(|host| host.particles_looped(&o.effect))
                    })
                    .map_err(q)?;
                s.push_bool(looped);
                Ok(1)
            }),
        )
        // The effect along an animation path (anims\*.anm, `CScriptParticlesCustom`'s
        // motion) isn't ported yet, so it stays where it's put.
        .function(
            "load_path",
            f!(|s| {
                s.with(1, |_: &ParticlesObject| ()).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "start_path",
            f!(|s| {
                s.with(1, |_: &ParticlesObject| ()).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "stop_path",
            f!(|s| {
                s.with(1, |_: &ParticlesObject| ()).map_err(q)?;
                Ok(0)
            }),
        )
        .function(
            "pause_path",
            f!(|s| {
                s.with(1, |_: &ParticlesObject| ()).map_err(q)?;
                Ok(0)
            }),
        )
        .register()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::engine::tests::engine_with_effects;
    use crate::game_object::ObjectSpawn;
    use crate::state::Value;

    #[test]
    fn the_host_plays_what_the_scripts_ask_and_it_goes_with_its_object() {
        let (mut engine, _, asked) = engine_with_effects(&[
            ("configs/system.ltx", "[actor]\nclass = O_ACTOR\n"),
            ("scripts/_g.script", ""),
        ]);
        engine.start();
        engine
            .spawn_object(ObjectSpawn {
                id: 0,
                name: "actor".into(),
                section: "actor".into(),
                position: [1.0, 2.0, 3.0],
                ..ObjectSpawn::default()
            })
            .unwrap();
        let took = |asked: &std::rc::Rc<std::cell::RefCell<Vec<String>>>| {
            asked.borrow_mut().split_off(0).join("; ")
        };
        let seen = engine
            .lua()
            .run_str(
                "local actor = level.object_by_id(0)
                 sound = sound_object('a\\\\wind')
                 sound:attach_tail('a\\\\tail')
                 sound:play(actor, 0.5, sound_object.looped)
                 local playing, length = sound:playing(), sound:length()
                 sound.volume = 0.25
                 sound:set_position(vector():set(4, 5, 6))
                 sound:play(actor, 0, sound_object.s2d)
                 sound:play_at_pos(actor, vector():set(7, 8, 9))
                 sound:play_no_feedback(actor, sound_object.s3d, 1, vector():set(1, 1, 1), 2)
                 sound:stop_deffered()
                 return playing, length, sound:playing(), sound.volume",
            )
            .unwrap();
        assert_eq!(
            seen,
            vec![
                Value::Bool(true),
                Value::Number(2012.0),
                Value::Bool(false),
                Value::Number(0.25)
            ]
        );
        assert_eq!(
            took(&asked),
            "sound a\\wind at [1.0, 2.0, 3.0] delay 0.5 volume 1 looped then a\\tail; \
             sound 1 now at [1.0, 2.0, 3.0] volume 0.25 frequency 1 from 0 to 0; sound 1 now at [4.0, 5.0, 6.0] volume 0.25 frequency 1 from 0 to 0; \
             sound 1 stops; sound a\\wind 2D delay 0 volume 0.25 then a\\tail; \
             sound 2 stops; sound a\\wind at [7.0, 8.0, 9.0] delay 0 volume 0.25 then a\\tail; \
             sound a\\wind at [1.0, 1.0, 1.0] delay 1 volume 2 then a\\tail; sound 3 stops softly"
        );
        // A sound still playing stops when its object goes.
        engine
            .lua()
            .run_str(
                "sound:play(nil) sound = nil collectgarbage('collect') collectgarbage('collect')",
            )
            .unwrap();
        assert_eq!(
            took(&asked),
            "sound a\\wind at [7.0, 8.0, 9.0] delay 0 volume 0.25 then a\\tail; sound 5 stops"
        );

        let seen = engine
            .lua()
            .run_str(
                "effect = particles_object('anomaly\\\\fire_loop')
                 effect:play_at_pos(vector():set(1, 2, 3))
                 local playing = effect:playing()
                 effect:move_to(vector():set(4, 5, 6), vector())
                 effect:play()
                 effect:stop()
                 return playing, effect:playing(), effect:looped(), particles_object('once'):looped()",
            )
            .unwrap();
        assert_eq!(
            seen,
            vec![
                Value::Bool(true),
                Value::Bool(false),
                Value::Bool(true),
                Value::Bool(false)
            ]
        );
        assert_eq!(
            took(&asked),
            "particles anomaly\\fire_loop at [1.0, 2.0, 3.0]; particles 6 to [4.0, 5.0, 6.0]; particles 6 stop softly; particles anomaly\\fire_loop at [4.0, 5.0, 6.0]; particles 7 stop"
        );
        // An effect that is playing is taken away with its object.
        engine
            .lua()
            .run_str(
                "effect:play() effect = nil collectgarbage('collect') collectgarbage('collect')",
            )
            .unwrap();
        assert_eq!(
            took(&asked),
            "particles anomaly\\fire_loop at [4.0, 5.0, 6.0]; particles 8 removed"
        );
    }
}
