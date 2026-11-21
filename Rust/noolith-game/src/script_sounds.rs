//! The game scripts' sounds (`sound_object`): the plain C++ of Unreal's
//! `FNoolithScriptEffects` (NoolithScriptEffects.cpp, on the `unreal-last`
//! branch), its sounds' part.
//!
//! The scripts play a sound by a handle and ask after it by that handle. A
//! sound may wait before it starts, and may have tails (`attach_tail`) that
//! play one after another once it ends; a looped one never ends, so it has
//! none. This keeps each sound's parts with when each starts and ends, by the
//! front end's clock, and says which parts are due to start; the front end
//! plays them, and stops them when they're stopped.
//!
//! `P` is what the front end plays a sound with (the scripts' `SoundPlay`).

use std::collections::BTreeMap;

/// One of a sound's parts: the sound itself, or one of its tails.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// When it starts and ends (s, the front end's clock); a looped one
    /// never ends.
    pub starts: f64,
    pub ends: Option<f64>,
    pub started: bool,
}

/// A sound the scripts play.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound<P> {
    pub play: P,
    pub parts: Vec<Part>,
}

/// A part due to start now: its sound's handle, its place among the parts,
/// its name, and what it is played with.
#[derive(Clone, Debug, PartialEq)]
pub struct Due<P> {
    pub handle: u32,
    pub index: usize,
    pub name: String,
    pub play: P,
}

/// The scripts' sounds, by handle.
#[derive(Clone, Debug)]
pub struct ScriptSounds<P> {
    sounds: BTreeMap<u32, Sound<P>>,
    next: u32,
}

impl<P> Default for ScriptSounds<P> {
    fn default() -> Self {
        ScriptSounds {
            sounds: BTreeMap::new(),
            next: 1,
        }
    }
}

impl<P: Clone> ScriptSounds<P> {
    /// A sound starts (`StartSound`): `names` are the sound and its tails,
    /// `length` each one's seconds (`None` for one that isn't there, which is
    /// left out). It starts after `delay` seconds. Returns its handle, or 0
    /// if none of it is there.
    pub fn start(
        &mut self,
        play: P,
        names: &[String],
        looped: bool,
        delay: f32,
        now: f64,
        length: impl Fn(&str) -> Option<f32>,
    ) -> u32 {
        // A loop never ends: it has no tails.
        let names = if looped {
            &names[..names.len().min(1)]
        } else {
            names
        };
        let mut at = now + f64::from(delay.max(0.0));
        let mut parts = Vec::new();
        for name in names {
            let Some(seconds) = length(name) else {
                continue;
            };
            let ends = (!looped).then(|| at + f64::from(seconds));
            parts.push(Part {
                name: name.clone(),
                starts: at,
                ends,
                started: false,
            });
            at += f64::from(seconds);
        }
        if parts.is_empty() {
            return 0;
        }
        let handle = self.next;
        self.next = self.next.checked_add(1).unwrap_or(1);
        self.sounds.insert(handle, Sound { play, parts });
        handle
    }

    /// Its position, volume and the rest change (`UpdateSound`). False if
    /// there's no such sound.
    pub fn update(&mut self, handle: u32, play: P) -> bool {
        match self.sounds.get_mut(&handle) {
            Some(sound) => {
                sound.play = play;
                true
            }
            None => false,
        }
    }

    /// It stops (`StopSound`): the parts that had started, for the front end
    /// to stop.
    pub fn stop(&mut self, handle: u32) -> Option<Sound<P>> {
        self.sounds.remove(&handle)
    }

    /// Whether it is still playing, or waiting for its turn
    /// (`IsSoundPlaying`).
    pub fn playing(&self, handle: u32, now: f64) -> bool {
        self.sounds.get(&handle).is_some_and(|sound| {
            sound
                .parts
                .iter()
                .any(|part| part.ends.is_none_or(|ends| now < ends))
        })
    }

    pub fn get(&self, handle: u32) -> Option<&Sound<P>> {
        self.sounds.get(&handle)
    }

    /// The parts whose turn has come, now started; the sounds that have
    /// ended go (`Tick`).
    pub fn due(&mut self, now: f64) -> Vec<Due<P>> {
        let mut due = Vec::new();
        for (&handle, sound) in &mut self.sounds {
            for (index, part) in sound.parts.iter_mut().enumerate() {
                if !part.started && part.starts <= now {
                    part.started = true;
                    due.push(Due {
                        handle,
                        index,
                        name: part.name.clone(),
                        play: sound.play.clone(),
                    });
                }
            }
        }
        self.sounds.retain(|_, sound| {
            sound
                .parts
                .iter()
                .any(|part| part.ends.is_none_or(|ends| now < ends))
        });
        due
    }

    pub fn len(&self) -> usize {
        self.sounds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sounds.is_empty()
    }

    /// The level is left: its sounds with it.
    pub fn clear(&mut self) {
        self.sounds.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Every sound is 2 s long, but "missing", which isn't there.
    fn two_seconds(name: &str) -> Option<f32> {
        (name != "missing").then_some(2.0)
    }

    #[test]
    fn a_sound_waits_then_plays_its_tails_in_turn() {
        let mut sounds = ScriptSounds::default();
        let handle = sounds.start(
            "play",
            &names(&["bell", "missing", "echo"]),
            false,
            1.0,
            10.0,
            two_seconds,
        );
        assert_ne!(handle, 0);
        // Waiting for its delay: playing, but nothing to start.
        assert!(sounds.due(10.5).is_empty());
        assert!(sounds.playing(handle, 10.5));
        let first = sounds.due(11.0);
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].handle, first[0].index), (handle, 0));
        assert_eq!(first[0].name, "bell");
        // The tail that's there follows the sound; the missing one is left
        // out.
        let second = sounds.due(13.0);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].name, "echo");
        assert!(sounds.playing(handle, 14.9));
        assert!(sounds.due(15.0).is_empty());
        assert!(!sounds.playing(handle, 15.0));
        assert!(sounds.is_empty(), "an ended sound goes");
    }

    #[test]
    fn a_loop_has_no_tails_and_plays_until_stopped() {
        let mut sounds = ScriptSounds::default();
        let handle = sounds.start(
            "play",
            &names(&["hum", "tail"]),
            true,
            0.0,
            0.0,
            two_seconds,
        );
        let due = sounds.due(0.0);
        assert_eq!(due.len(), 1);
        assert!(sounds.due(100.0).is_empty());
        assert!(sounds.playing(handle, 100.0));
        let stopped = sounds.stop(handle).expect("it was playing");
        assert_eq!(stopped.parts.len(), 1);
        assert!(!sounds.playing(handle, 100.0));
    }

    #[test]
    fn a_sound_that_isnt_there_has_no_handle() {
        let mut sounds: ScriptSounds<&str> = ScriptSounds::default();
        assert_eq!(
            sounds.start("play", &names(&["missing"]), false, 0.0, 0.0, two_seconds),
            0
        );
        assert!(!sounds.update(7, "play"));
    }
}
