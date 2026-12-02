//! Skinned models' motions, played as X-Ray plays them: the converted
//! animation sets (.nanim), the blends and their mixing, partitions, FX
//! motions and root motion, and which sets a model plays. The plain part of
//! NoolithSkeletal.cpp, on the `unreal-last` branch: `FNoolithAnimSet`,
//! `FNoolithBlend`, `FNoolithAnimInstanceProxy::Evaluate`,
//! `UNoolithAnimInstance`, `UNoolithSkeletalSubsystem`'s index, and the
//! motions `ANoolithAnimatedModel` picks. (Its Unreal part, the skeletal mesh
//! builder, is the front end's.)
//!
//! As `CKinematicsAnimated` does:
//!
//! - a motion plays on its partition of the skeleton (a stalker's legs,
//!   torso and head play different motions at once), or on all of them;
//! - a new motion on a partition fades in at its accrue rate while the ones
//!   before fade out at its falloff rate, unless it's marked not to mix
//!   (`LL_PlayCycle`, `CBlend`);
//! - the blends on a bone are mixed in turn, each by its share of the weight
//!   so far (`MixInterlerp`);
//! - an FX motion plays on one bone and everything below it, mixed in with
//!   the cycles there: its weight rises to its power and at once falls again
//!   (`LL_PlayFX`);
//! - a root mover motion carries the object along with its root bone
//!   (`animation_movement_controller`).
//!
//! Keys, bind poses and poses are bone-local and in the converter's space
//! (cm), as the .nanim and .nmesh files have them.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;

use noolith_data::animation::{
    MOTION_FX, MOTION_IDLE, MOTION_NO_MIX, MOTION_ROOT_MOVER, MOTION_STOP_AT_END, NANIM_MAGIC,
};
use noolith_data::json::{parse_json, read_text_file};
use noolith_data::mesh::MeshBone;
use noolith_data::paths::wildcard_match;

/// The part or bone of a motion that plays on every partition.
const ALL_PARTS: u16 = 0xFFFF;
/// X-Ray's `MAX_BLENDED`: the most blends at a time on a partition, and the
/// most FX motions.
const MAX_BLENDED: usize = 16;
/// The longest step a frame takes (`CKinematicsAnimated::UpdateTracks`).
const LONGEST_STEP: f32 = 0.066;

/// A bone's transform: a rotation (x, y, z, w) and a translation (cm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub rotation: [f32; 4],
    pub translation: [f32; 3],
}

impl Key {
    pub const IDENTITY: Key = Key {
        rotation: [0.0, 0.0, 0.0, 1.0],
        translation: [0.0; 3],
    };
}

fn normalized(q: [f32; 4]) -> [f32; 4] {
    let size = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    if size > 1e-8 {
        q.map(|c| c / size)
    } else {
        Key::IDENTITY.rotation
    }
}

/// `FQuat::Slerp`: from one rotation to another the short way, normalized.
pub fn slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let raw: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    let cosine = raw.abs();
    let (from, to) = if cosine < 0.9999 {
        let angle = cosine.acos();
        let sine = angle.sin();
        (((1.0 - t) * angle).sin() / sine, (t * angle).sin() / sine)
    } else {
        (1.0 - t, t)
    };
    let to = if raw < 0.0 { -to } else { to };
    normalized([0, 1, 2, 3].map(|i| a[i] * from + b[i] * to))
}

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// One motion of an animation set (`CMotionDef` and its keys).
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub name: String,
    pub frames: u32,
    pub flags: u32,
    /// The partition it plays on (0xFFFF: all); an FX motion: its bone's
    /// track.
    pub part_or_bone: u16,
    pub speed: f32,
    pub power: f32,
    pub accrue: f32,
    pub falloff: f32,
    /// For each track: one key (constant) or one a frame.
    pub rotations: Vec<Vec<[f32; 4]>>,
    pub translations: Vec<Vec<[f32; 3]>>,
}

impl Motion {
    /// Whether it starts over at its end, or holds its last frame.
    pub fn loops(&self) -> bool {
        self.flags & MOTION_STOP_AT_END == 0
    }

    /// Seconds (`CMotion::GetLength`: frames / 30).
    pub fn length(&self) -> f32 {
        self.frames.max(1) as f32 / 30.0
    }

    fn is_fx(&self) -> bool {
        self.flags & MOTION_FX != 0
    }
}

/// A partition of the skeleton (X-Ray's legs, torso, head...): motions play
/// on one at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimPart {
    pub name: String,
    pub tracks: Vec<u32>,
}

/// An X-Ray animation set (.omf, or the motions inside a model), converted
/// to .nanim.
#[derive(Clone, Debug, PartialEq)]
pub struct AnimSet {
    pub fps: f32,
    /// Bone names, lower case.
    pub tracks: Vec<String>,
    /// Empty in .nanim files from before version 2.
    pub parts: Vec<AnimPart>,
    pub motions: Vec<Motion>,
    index: HashMap<String, usize>,
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let bytes = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(bytes)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn f32(&mut self) -> Option<f32> {
        self.u32().map(f32::from_bits)
    }

    fn string(&mut self) -> Option<String> {
        let length = usize::from(self.u16()?);
        Some(String::from_utf8_lossy(self.take(length)?).into_owned())
    }

    fn floats<const N: usize>(&mut self) -> Option<[f32; N]> {
        let mut out = [0.0; N];
        for value in &mut out {
            *value = self.f32()?;
        }
        Some(out)
    }
}

impl AnimSet {
    /// Reads a .nanim file. The messages are the Unreal loader's.
    pub fn read(bytes: &[u8]) -> Result<AnimSet, String> {
        let mut r = Reader { bytes, at: 0 };
        let truncated = || "truncated .nanim file".to_owned();
        let (magic, version) = (r.u32(), r.u32());
        if magic != Some(NANIM_MAGIC) || !matches!(version, Some(1 | 2)) {
            return Err("not a .nanim file of this version; convert the game again".to_owned());
        }
        let fps = r.f32().ok_or_else(truncated)?;
        let track_count = r.u32().ok_or_else(truncated)? as usize;
        let motion_count = r.u32().ok_or_else(truncated)? as usize;
        if track_count > 4096 || motion_count > 100_000 {
            return Err("unreasonable animation set".to_owned());
        }
        let mut set = AnimSet {
            fps,
            tracks: Vec::with_capacity(track_count),
            parts: Vec::new(),
            motions: Vec::new(),
            index: HashMap::new(),
        };
        for _ in 0..track_count {
            set.tracks
                .push(r.string().ok_or_else(truncated)?.to_lowercase());
        }
        if version == Some(2) {
            let part_count = r.u32().ok_or_else(truncated)?;
            for _ in 0..part_count.min(64) {
                let name = r.string().ok_or_else(truncated)?;
                let count = r.u32().ok_or_else(truncated)? as usize;
                let mut tracks = Vec::new();
                for _ in 0..count.min(track_count) {
                    tracks.push(r.u32().ok_or_else(truncated)?);
                }
                set.parts.push(AnimPart { name, tracks });
            }
        }
        for _ in 0..motion_count {
            let name = r.string().ok_or_else(truncated)?;
            let frames = r.u32().ok_or_else(truncated)?;
            let flags = r.u32().ok_or_else(truncated)?;
            let [speed, power, accrue, falloff] = r.floats().ok_or_else(truncated)?;
            let part_or_bone = r.u16().ok_or_else(truncated)?;
            r.u16().ok_or_else(truncated)?;
            let mut motion = Motion {
                name,
                frames,
                flags,
                part_or_bone,
                speed,
                power,
                accrue,
                falloff,
                rotations: Vec::with_capacity(track_count),
                translations: Vec::with_capacity(track_count),
            };
            for _ in 0..track_count {
                let keys = r
                    .u32()
                    .filter(|&keys| keys <= 1_000_000)
                    .ok_or_else(truncated)?;
                let mut rotations = Vec::with_capacity(keys as usize);
                for _ in 0..keys {
                    rotations.push(normalized(r.floats().ok_or_else(truncated)?));
                }
                motion.rotations.push(rotations);
                let keys = r
                    .u32()
                    .filter(|&keys| keys <= 1_000_000)
                    .ok_or_else(truncated)?;
                let mut translations = Vec::with_capacity(keys as usize);
                for _ in 0..keys {
                    translations.push(r.floats().ok_or_else(truncated)?);
                }
                motion.translations.push(translations);
            }
            set.index
                .insert(motion.name.to_lowercase(), set.motions.len());
            set.motions.push(motion);
        }
        Ok(set)
    }

    /// A motion by its name, in any case.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.index.get(&name.to_lowercase()).copied()
    }

    /// A track's bone-local transform at a time (s) into a motion: the keys
    /// of the frame before and after (both modulo the key count; the blend
    /// keeps the time inside the motion), interpolated.
    pub fn sample(&self, motion: usize, track: usize, time: f32) -> Key {
        let motion = &self.motions[motion];
        let frame = time.max(0.0) * self.fps;
        let first = frame.floor();
        let (a, f) = (first as usize, frame - first);
        let rotation = match motion.rotations[track].as_slice() {
            [] => Key::IDENTITY.rotation,
            [only] => *only,
            keys => slerp(keys[a % keys.len()], keys[(a + 1) % keys.len()], f),
        };
        let translation = match motion.translations[track].as_slice() {
            [] => [0.0; 3],
            [only] => *only,
            keys => lerp(keys[a % keys.len()], keys[(a + 1) % keys.len()], f),
        };
        Key {
            rotation,
            translation,
        }
    }
}

/// A model's bones: their names (lower case), parents and bind pose.
#[derive(Clone, Debug, PartialEq)]
pub struct Skeleton {
    pub names: Vec<String>,
    /// `None` for a root.
    pub parents: Vec<Option<usize>>,
    pub rest: Vec<Key>,
}

impl Skeleton {
    /// The skeleton of a .nmesh's bones.
    pub fn of(bones: &[MeshBone]) -> Skeleton {
        Skeleton {
            names: bones.iter().map(|bone| bone.name.to_lowercase()).collect(),
            parents: bones
                .iter()
                .enumerate()
                .map(|(index, bone)| {
                    usize::try_from(bone.parent)
                        .ok()
                        .filter(|&parent| parent < index)
                })
                .collect(),
            rest: bones
                .iter()
                .map(|bone| Key {
                    rotation: normalized(bone.rotation),
                    translation: bone.position,
                })
                .collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BlendState {
    Accrue,
    Falloff,
}

/// One motion playing (X-Ray's `CBlend`).
#[derive(Clone, Debug)]
struct Blend {
    set: usize,
    motion: usize,
    /// A cycle's partition; `None` for an FX.
    part: Option<usize>,
    /// An FX: the bones it plays on.
    fx_bones: Option<Arc<Vec<bool>>>,
    id: u32,
    time: f32,
    time_total: f32,
    amount: f32,
    accrue_rate: f32,
    falloff_rate: f32,
    power: f32,
    speed: f32,
    stop_at_end: bool,
    at_end: bool,
    state: BlendState,
}

impl Blend {
    fn is_fx(&self) -> bool {
        self.fx_bones.is_some()
    }

    /// `CBlend::update_time`: looping motions wrap a frame before their
    /// length; the others stop there. True once a stop-at-end motion has
    /// reached its end.
    fn update_time(&mut self, dt: f32) -> bool {
        const END: f32 = 1.0 / 30.0 + 1e-4;
        let quant = dt * self.speed;
        self.time += quant;
        let forward = quant > 0.0;
        let end = forward && self.time > self.time_total - END;
        let begin = !forward && self.time < 0.0;
        if !self.stop_at_end {
            if begin {
                self.time += self.time_total;
            }
            if end {
                self.time -= self.time_total - END;
            }
            self.time = self.time.max(0.0);
            return false;
        }
        if !end && !begin {
            return false;
        }
        self.time = if end {
            (self.time_total - END).max(0.0)
        } else {
            0.0
        };
        self.at_end = true;
        true
    }
}

/// Plays X-Ray motions on a skeleton, as `CKinematicsAnimated` does.
#[derive(Clone, Debug)]
pub struct Animator {
    skeleton: Arc<Skeleton>,
    /// The sets the model can play, in X-Ray's order: the last set with a
    /// name wins.
    sets: Vec<Arc<AnimSet>>,
    /// For each set, each bone's track in it.
    tracks: Vec<Arc<Vec<Option<usize>>>>,
    /// Each bone's partition.
    bone_parts: Vec<usize>,
    part_count: usize,
    blends: Vec<Blend>,
    next_id: u32,
    /// The blend carrying the object by its root bone, if one is.
    root_blend: Option<u32>,
    root_started: bool,
}

impl Animator {
    /// An animator of a skeleton with the sets it can play
    /// (`SetAnimSets`). The skeleton's partitions are those of the first set
    /// that has any: in X-Ray every set of a skeleton has the same ones.
    pub fn new(skeleton: Arc<Skeleton>, sets: Vec<Arc<AnimSet>>) -> Animator {
        let tracks: Vec<Arc<Vec<Option<usize>>>> = sets
            .iter()
            .map(|set| {
                Arc::new(
                    skeleton
                        .names
                        .iter()
                        .map(|bone| set.tracks.iter().position(|track| track == bone))
                        .collect(),
                )
            })
            .collect();
        let mut bone_parts = vec![0; skeleton.len()];
        let mut part_count = 1;
        if let Some(at) = sets.iter().position(|set| !set.parts.is_empty()) {
            let set = &sets[at];
            for (bone, track) in tracks[at].iter().enumerate() {
                let part = track.and_then(|track| {
                    set.parts
                        .iter()
                        .position(|part| part.tracks.contains(&(track as u32)))
                });
                bone_parts[bone] = part.unwrap_or(0);
            }
            part_count = set.parts.len();
        }
        Animator {
            skeleton,
            sets,
            tracks,
            bone_parts,
            part_count,
            blends: Vec::new(),
            next_id: 1,
            root_blend: None,
            root_started: false,
        }
    }

    pub fn skeleton(&self) -> &Skeleton {
        &self.skeleton
    }

    pub fn sets(&self) -> &[Arc<AnimSet>] {
        &self.sets
    }

    pub fn part_count(&self) -> usize {
        self.part_count
    }

    /// The set and motion a name is: the last set that has it wins, as later
    /// references override (`ID_Cycle_Safe`).
    fn find(&self, name: &str) -> Option<(usize, usize)> {
        (0..self.sets.len())
            .rev()
            .find_map(|set| self.sets[set].find(name).map(|motion| (set, motion)))
    }

    /// How long a motion runs once at its speed (s), if a set has it.
    pub fn motion_length(&self, name: &str) -> Option<f32> {
        let (set, motion) = self.find(name)?;
        let motion = &self.sets[set].motions[motion];
        Some(motion.length() / motion.speed.max(0.01))
    }

    /// The newest motion playing on a partition.
    pub fn motion_name(&self, part: usize) -> Option<&str> {
        self.blends
            .iter()
            .rev()
            .find(|blend| blend.part == Some(part))
            .map(|blend| self.sets[blend.set].motions[blend.motion].name.as_str())
    }

    /// `LL_PlayCycle` on one partition. Returns the blend's id.
    fn play_on_part(&mut self, set: usize, motion: usize, part: usize) -> u32 {
        let def = &self.sets[set].motions[motion];
        // Already the newest on this partition and looping: it carries on. A
        // stop-at-end motion starts again, as LL_PlayCycle always makes a
        // new blend.
        if let Some(newest) = self.blends.iter().rev().find(|b| b.part == Some(part))
            && newest.set == set
            && newest.motion == motion
            && newest.state != BlendState::Falloff
            && !newest.stop_at_end
            && !newest.at_end
        {
            return newest.id;
        }
        // Mixing, what plays on the partition fades out at the new motion's
        // falloff rate (LL_FadeCycle); not mixing, it stops at once
        // (LL_CloseCycle).
        let mix = def.flags & MOTION_NO_MIX == 0;
        let falloff = def.falloff;
        if mix {
            for blend in self.blends.iter_mut().filter(|b| b.part == Some(part)) {
                blend.state = BlendState::Falloff;
                blend.falloff_rate = falloff;
            }
        } else {
            self.blends.retain(|blend| blend.part != Some(part));
        }
        // IBlendSetup: weight from (almost) nothing, or full at once; a
        // cycle's power is 1.
        let def = &self.sets[set].motions[motion];
        let id = self.next_id;
        self.next_id += 1;
        self.blends.push(Blend {
            set,
            motion,
            part: Some(part),
            fx_bones: None,
            id,
            time: 0.0,
            time_total: def.length(),
            amount: if mix { 1e-4 } else { 1.0 },
            accrue_rate: def.accrue,
            falloff_rate: 0.0,
            power: 1.0,
            speed: def.speed,
            stop_at_end: !def.loops(),
            at_end: false,
            state: BlendState::Accrue,
        });
        // No more than 16 at a time on a partition: the oldest go.
        let mut on_part = 0;
        let mut keep = vec![true; self.blends.len()];
        for (index, blend) in self.blends.iter().enumerate().rev() {
            if blend.part == Some(part) {
                on_part += 1;
                keep[index] = on_part <= MAX_BLENDED;
            }
        }
        let mut keep = keep.into_iter();
        self.blends.retain(|_| keep.next().unwrap_or(true));
        id
    }

    /// `LL_PlayFX`: on the motion's bone (the root if none) and everything
    /// below it.
    fn play_fx(&mut self, set: usize, motion: usize) {
        if self.blends.iter().filter(|blend| blend.is_fx()).count() >= MAX_BLENDED {
            return;
        }
        let def = &self.sets[set].motions[motion];
        let bone = self.sets[set]
            .tracks
            .get(usize::from(def.part_or_bone))
            .filter(|_| def.part_or_bone != ALL_PARTS)
            .and_then(|name| self.skeleton.names.iter().position(|bone| bone == name))
            .unwrap_or(0);
        let under = (0..self.skeleton.len())
            .map(|mut at| {
                loop {
                    if at == bone {
                        return true;
                    }
                    match self.skeleton.parents[at] {
                        Some(parent) => at = parent,
                        None => return false,
                    }
                }
            })
            .collect();
        let id = self.next_id;
        self.next_id += 1;
        // IFXBlendSetup.
        self.blends.push(Blend {
            set,
            motion,
            part: None,
            fx_bones: Some(Arc::new(under)),
            id,
            time: 0.0,
            time_total: def.length(),
            amount: 1e-4,
            accrue_rate: def.accrue,
            falloff_rate: def.falloff,
            power: def.power,
            speed: def.speed,
            stop_at_end: false,
            at_end: false,
            state: BlendState::Accrue,
        });
    }

    /// Plays a motion by name, in any case: on its partition, or on all of
    /// them; an FX on its bone. False if no set has it (X-Ray plays nothing
    /// then). A root mover starts carrying the object from where it stands.
    pub fn play(&mut self, name: &str) -> bool {
        let Some((set, motion)) = self.find(name) else {
            return false;
        };
        let def = &self.sets[set].motions[motion];
        if def.is_fx() {
            self.play_fx(set, motion);
            return true;
        }
        let (part, root_mover) = (
            usize::from(def.part_or_bone),
            def.flags & MOTION_ROOT_MOVER != 0,
        );
        let id = if def.part_or_bone == ALL_PARTS || part >= self.part_count {
            // The first partition's blend steers root motion.
            let mut first = None;
            for part in 0..self.part_count {
                let id = self.play_on_part(set, motion, part);
                first.get_or_insert(id);
            }
            first.unwrap_or(0)
        } else {
            self.play_on_part(set, motion, part)
        };
        if root_mover && self.root_blend != Some(id) {
            self.root_blend = Some(id);
            self.root_started = true;
        }
        true
    }

    /// A frame of the blends: their times, their weights rising and falling,
    /// and the ones faded out gone.
    pub fn update(&mut self, dt: f32) {
        let dt = dt.min(LONGEST_STEP);
        for blend in &mut self.blends {
            if blend.is_fx() {
                // LL_UpdateFxTracks: up to its power, then straight back
                // down, at the motion's speed.
                blend.update_time(dt);
                if blend.state == BlendState::Accrue {
                    blend.amount += dt * blend.accrue_rate * blend.power * blend.speed;
                    if blend.amount >= blend.power {
                        blend.amount = blend.power;
                        blend.state = BlendState::Falloff;
                    }
                } else {
                    blend.amount -= dt * blend.falloff_rate * blend.power * blend.speed;
                }
            } else if blend.state == BlendState::Accrue {
                // CBlend::update_play.
                blend.amount =
                    (blend.amount + dt * blend.accrue_rate * blend.power).clamp(0.0, blend.power);
                blend.update_time(dt);
            } else {
                // CBlend::update_falloff.
                blend.update_time(dt);
                blend.amount -= dt * blend.falloff_rate * blend.power;
            }
        }
        self.blends
            .retain(|blend| blend.state == BlendState::Accrue || blend.amount > 0.0);
        // The root mover gone (BlendDestroy): the object stays where it got
        // to.
        if self.root_key().is_none() {
            self.root_blend = None;
        }
    }

    /// Whether a root mover has started carrying the object since this was
    /// last asked: the front end notes where the object stands then.
    pub fn take_root_started(&mut self) -> bool {
        std::mem::take(&mut self.root_started)
    }

    /// While a root mover carries the object: its root bone's pose, which
    /// the object has on top of where it stood when the motion started
    /// (`animation_movement_controller::OnFrame`).
    pub fn root_key(&self) -> Option<Key> {
        let id = self.root_blend?;
        let blend = self.blends.iter().find(|blend| blend.id == id)?;
        let track = (*self.tracks[blend.set].first()?)?;
        Some(self.sets[blend.set].sample(blend.motion, track, blend.time))
    }

    /// The pose now: each bone's transform in its parent
    /// (`FNoolithAnimInstanceProxy::Evaluate`).
    pub fn pose(&self) -> Vec<Key> {
        let mut out = Vec::with_capacity(self.skeleton.rest.len());
        self.pose_into(&mut out);
        out
    }

    /// Zero-allocation variant of [`Self::pose`] writing into `pose` and skipping
    /// quaternion `slerp` (`acos` + `3× sin` + `sqrt`) on `index == 0` (`weight == 1.0`) bones.
    pub fn pose_into(&self, pose: &mut Vec<Key>) {
        pose.clear();
        pose.extend_from_slice(&self.skeleton.rest);
        if self.blends.is_empty() {
            return;
        }
        let root_moving = self.root_blend.is_some();
        let mut on_bone: [Option<&Blend>; 16] = [None; 16];
        for (bone, key) in pose.iter_mut().enumerate() {
            let part = self.bone_parts[bone];
            let mut count = 0usize;
            for b in &self.blends {
                if b.part == Some(part) && count < on_bone.len() {
                    on_bone[count] = Some(b);
                    count += 1;
                }
            }
            if count == 0 {
                for b in &self.blends {
                    if !b.is_fx() && count < on_bone.len() {
                        on_bone[count] = Some(b);
                        count += 1;
                    }
                }
            }
            for b in &self.blends {
                if count < on_bone.len()
                    && b.fx_bones
                        .as_ref()
                        .is_some_and(|bones| bones.get(bone) == Some(&true))
                {
                    on_bone[count] = Some(b);
                    count += 1;
                }
            }
            if count > 2 {
                on_bone[..count].sort_unstable_by(|a, b| {
                    let aw = a.map_or(0.0, |x| x.amount);
                    let bw = b.map_or(0.0, |x| x.amount);
                    bw.total_cmp(&aw)
                });
            }
            let rest = *key;
            let mut total = 0.0;
            for (index, blend_opt) in on_bone[..count].iter().enumerate() {
                let Some(blend) = *blend_opt else {
                    continue;
                };
                let sampled = match self.tracks[blend.set][bone] {
                    Some(track) => self.sets[blend.set].sample(blend.motion, track, blend.time),
                    None => rest,
                };
                total += blend.amount;
                if index == 0 {
                    *key = sampled;
                } else {
                    let weight = if total > 1e-4 {
                        (blend.amount / total).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    if weight >= 1.0 - 1e-5 {
                        *key = sampled;
                    } else if weight > 1e-5 {
                        key.rotation = slerp(key.rotation, sampled.rotation, weight);
                        key.translation = lerp(key.translation, sampled.translation, weight);
                    }
                }
            }
            if root_moving && bone == 0 {
                *key = Key::IDENTITY;
            }
        }
    }

    /// The idle a partition stands in (`PickIdle`). A stalker stands
    /// unarmed: legs norm_idle_0, torso norm_torso_0_idle_0, head
    /// head_idle_0; monsters have a stand_idle; otherwise a motion of the
    /// partition marked idle, or named so, or any.
    pub fn pick_idle(&self, part: usize) -> Option<&str> {
        const IDLES: [&str; 11] = [
            "norm_idle_0",
            "norm_torso_0_idle_0",
            "head_idle_0",
            "stand_idle_0",
            "stand_idle",
            "idle_0_idle_0",
            "idle_0",
            "idle",
            "norm_idle_1",
            "stand_idle_1",
            "idle_1",
        ];
        let on_part = |motion: &Motion| {
            !motion.is_fx()
                && (usize::from(motion.part_or_bone) == part || motion.part_or_bone == ALL_PARTS)
        };
        for name in IDLES {
            // The one `play` would pick; if it's on another partition, on to
            // the next name.
            if let Some((set, motion)) = self.find(name) {
                let motion = &self.sets[set].motions[motion];
                if on_part(motion) {
                    return Some(&motion.name);
                }
            }
        }
        let passes: [fn(&Motion) -> bool; 3] = [
            |motion| motion.flags & MOTION_IDLE != 0,
            |motion| motion.name.contains("idle"),
            |_| true,
        ];
        passes.into_iter().find_map(|matches| {
            self.sets.iter().rev().find_map(|set| {
                set.motions
                    .iter()
                    .find(|motion| matches(motion) && on_part(motion))
                    .map(|motion| motion.name.as_str())
            })
        })
    }

    /// Starts the idle X-Ray's characters and monsters stand in, on every
    /// partition: an idle on every partition is started once, not once a
    /// partition.
    pub fn play_idle(&mut self) {
        let mut started: Vec<String> = Vec::new();
        for part in 0..self.part_count {
            if let Some(idle) = self.pick_idle(part).map(str::to_owned)
                && !started.contains(&idle)
            {
                self.play(&idle);
                started.push(idle);
            }
        }
    }

    /// Plays a motion, or the idle if it is empty or no set has it.
    pub fn play_or_idle(&mut self, motion: &str) -> bool {
        let played = !motion.is_empty() && self.play(motion);
        if !played {
            self.play_idle();
        }
        played
    }

    /// Walking or running (`PlayMove`): a stalker's legs and torso, each on
    /// its partition, or a monster's walk or run.
    pub fn play_move(&mut self, run: bool) -> bool {
        if self.play(if run {
            "norm_run_fwd_0"
        } else {
            "norm_walk_fwd_0"
        }) {
            self.play(if run {
                "norm_torso_0_run_0"
            } else {
                "norm_torso_0_walk_0"
            });
            return true;
        }
        // CControlAnimationBase's eAnimWalkFwd and eAnimRun.
        const RUNS: [&str; 4] = ["stand_run_fwd_0", "stand_run_0", "run_fwd_0", "run_0"];
        const WALKS: [&str; 4] = ["stand_walk_fwd_0", "stand_walk_0", "walk_fwd_0", "walk_0"];
        if (if run { RUNS } else { WALKS })
            .iter()
            .any(|name| self.play(name))
        {
            return true;
        }
        let kind = if run { "run_fwd" } else { "walk_fwd" };
        let named: Vec<String> = self
            .sets
            .iter()
            .flat_map(|set| &set.motions)
            .filter(|motion| !motion.is_fx() && motion.name.contains(kind))
            .map(|motion| motion.name.clone())
            .collect();
        named.iter().any(|name| self.play(name))
    }

    /// Crouched idle, walk or run (`cr_*`), falling back to standing movement/idle.
    pub fn play_crouch(&mut self, moving: bool, run: bool) -> bool {
        if !moving {
            if self.play("cr_idle_0") || self.play("cr_idle_1") {
                self.play("cr_torso_0_aim_0");
                return true;
            }
            self.play_idle();
            return false;
        }
        let legs = if run { "cr_run_fwd_0" } else { "cr_walk_fwd_0" };
        if self.play(legs) {
            self.play("cr_torso_0_aim_0");
            return true;
        }
        self.play_move(run)
    }

    /// Monster melee attack (`stand_attack_*`), falling back to idle.
    pub fn play_attack(&mut self) -> bool {
        for name in ["stand_attack_0", "stand_attack_1", "attack_0"] {
            if self.play(name) {
                return true;
            }
        }
        let named: Vec<String> = self
            .sets
            .iter()
            .flat_map(|set| &set.motions)
            .filter(|motion| !motion.is_fx() && motion.name.contains("attack"))
            .map(|motion| motion.name.clone())
            .collect();
        if named.iter().any(|name| self.play(name)) {
            return true;
        }
        self.play_idle();
        false
    }

    /// Dying (`PlayDeath`): a stalker's norm_death_*, or else a monster's
    /// stand_die_*, or else death_*, or else any other death: the first, by
    /// name, the sets have. (Unreal's took the first of them all by name.)
    pub fn play_death(&mut self) -> bool {
        let deaths: BTreeSet<String> = self
            .sets
            .iter()
            .flat_map(|set| &set.motions)
            .filter(|motion| !motion.is_fx())
            .map(|motion| motion.name.to_lowercase())
            .filter(|name| {
                (name.contains("death") || name.contains("_die")) && !name.contains("dead")
            })
            .collect();
        // The kinds in that order, each by name: a crouched death
        // ("cr_death_03") sorts before a standing one, and would leave a body
        // standing.
        let rank = |name: &str| {
            ["norm_death", "stand_die", "death"]
                .iter()
                .position(|kind| name.starts_with(kind))
                .unwrap_or(3)
        };
        let mut deaths: Vec<String> = deaths.into_iter().collect();
        deaths.sort_by_key(|name| rank(name));
        deaths.iter().any(|name| self.play(name))
    }
}

/// A model's key under a converted game: "actors\\stalker\\stalker_1.ogf"
/// is "meshes/actors/stalker/stalker_1" (`ModelKey`).
pub fn model_key(path: &str) -> String {
    let mut key = path.to_lowercase().replace('\\', "/").trim().to_owned();
    for extension in [".ogf", ".omf", ".nmesh"] {
        if key.ends_with(extension) {
            key.truncate(key.len() - extension.len());
            break;
        }
    }
    if !key.starts_with("meshes/") {
        key.insert_str(0, "meshes/");
    }
    key
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ModelInfo {
    skinned: bool,
    /// "actors\\stalker_animation, ..." (`OGF_S_MOTION_REFS`).
    motion_refs: String,
    /// Embedded `.ogf` `OGF_S_USERDATA` ini snippet (`#include "models\\..."`).
    user_data: String,
}

/// A converted game's skinned models and animation sets: models.json gives
/// each model's motion references, which name .nanim files; a model with
/// motions of its own has a .nanim beside it (animations.json lists them).
#[derive(Clone, Debug, Default)]
pub struct ModelIndex {
    models: HashMap<String, ModelInfo>,
    sets: BTreeSet<String>,
}

impl ModelIndex {
    /// The index of the texts of models.json and animations.json.
    pub fn parse(models: &str, animations: &str) -> ModelIndex {
        let mut index = ModelIndex::default();
        if let Some(json) = parse_json(models)
            && let Some(list) = json.find("models")
        {
            for (key, entry) in list.members() {
                let info = ModelInfo {
                    skinned: entry.bool_or("skinned", false),
                    motion_refs: entry.string_or("motions", ""),
                    user_data: entry
                        .string_or("userData", "")
                        .trim_end_matches('\0')
                        .to_owned(),
                };
                index.models.insert(key.to_lowercase(), info);
            }
        }
        if let Some(json) = parse_json(animations)
            && let Some(list) = json.find("sets")
        {
            index
                .sets
                .extend(list.members().iter().map(|(key, _)| key.to_lowercase()));
        }
        index
    }

    /// The index of a converted game (`ConvertedData/<game>`).
    pub fn read(game: &Path) -> ModelIndex {
        ModelIndex::parse(
            &read_text_file(&game.join("models.json")),
            &read_text_file(&game.join("animations.json")),
        )
    }

    /// Embedded `OGF_S_USERDATA` ini text of a model, if `models.json` has one.
    pub fn user_data(&self, model: &str) -> Option<&str> {
        let key = crate::physics::physics_key(model);
        self.models
            .get(&key)
            .map(|info| info.user_data.as_str())
            .filter(|s| !s.is_empty())
    }

    /// Whether a model is skinned and has motions to play.
    pub fn is_animated(&self, model: &str) -> bool {
        let key = model_key(model);
        self.models.get(&key).is_some_and(|info| {
            info.skinned && (!info.motion_refs.is_empty() || self.sets.contains(&key))
        })
    }

    /// The animation sets a model plays, by their keys and in X-Ray's order
    /// (`CKinematicsAnimated::Load`): the sets it refers to if there are
    /// any, else its own motions; never both. A reference with a wildcard
    /// ("actors\\stalker_hero\\*.omf") is every set that matches, in name
    /// order.
    pub fn set_keys(&self, model: &str) -> Vec<String> {
        let key = model_key(model);
        let Some(info) = self.models.get(&key) else {
            return Vec::new();
        };
        let refs: Vec<&str> = info
            .motion_refs
            .split(',')
            .filter(|reference| !reference.is_empty())
            .collect();
        if refs.is_empty() {
            return self.sets.get(&key).cloned().into_iter().collect();
        }
        let mut keys = Vec::new();
        for reference in refs {
            let wanted = model_key(reference);
            if wanted.contains('*') {
                keys.extend(
                    self.sets
                        .iter()
                        .filter(|set| wildcard_match(&wanted, set))
                        .cloned(),
                );
            } else if self.sets.contains(&wanted) {
                keys.push(wanted);
            }
        }
        keys
    }
}

/// The animation sets read so far, by key: each is read once and shared.
#[derive(Default)]
pub struct AnimSets {
    sets: HashMap<String, Option<Arc<AnimSet>>>,
}

impl AnimSets {
    /// The sets a model plays, read from a converted game the first time
    /// they're wanted. What can't be read is left out, and said in
    /// `problems` once.
    pub fn load(
        &mut self,
        game: &Path,
        index: &ModelIndex,
        model: &str,
        problems: &mut Vec<String>,
    ) -> Vec<Arc<AnimSet>> {
        index
            .set_keys(model)
            .into_iter()
            .filter_map(|key| {
                self.sets
                    .entry(key.clone())
                    .or_insert_with(|| {
                        let file = game.join(format!("{key}.nanim"));
                        let read = std::fs::read(&file)
                            .map_err(|_| format!("cannot read {}", file.display()))
                            .and_then(|bytes| AnimSet::read(&bytes));
                        match read {
                            Ok(set) => Some(Arc::new(set)),
                            Err(error) => {
                                problems.push(format!("animations {key}: {error}"));
                                None
                            }
                        }
                    })
                    .clone()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::animation::{
        AnimationMotion, AnimationPart, AnimationSet, AnimationTrack, write_nanim,
    };

    const DT: f32 = 1.0 / 60.0;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// A turn about the converter's up (z) by degrees.
    fn turn(degrees: f32) -> [f32; 4] {
        let half = degrees.to_radians() / 2.0;
        [0.0, 0.0, half.sin(), half.cos()]
    }

    fn angle(q: [f32; 4]) -> f32 {
        (2.0 * q[2].atan2(q[3])).to_degrees()
    }

    /// A motion whose every track turns steadily to `degrees` and moves along
    /// x to `reach` over its frames.
    fn motion(
        name: &str,
        part: u16,
        flags: u32,
        frames: u32,
        degrees: f32,
        reach: f32,
    ) -> AnimationMotion {
        // How far through the motion a frame is; a single frame is its end.
        let along = |frame: u32| {
            if frames > 1 {
                frame as f32 / (frames - 1) as f32
            } else {
                1.0
            }
        };
        let track = AnimationTrack {
            rotations: (0..frames).map(|f| turn(degrees * along(f))).collect(),
            translations: (0..frames).map(|f| [reach * along(f), 0.0, 0.0]).collect(),
        };
        AnimationMotion {
            name: name.to_owned(),
            frames,
            flags,
            part_or_bone: part,
            tracks: vec![track; 3],
            ..AnimationMotion::default()
        }
    }

    /// A set of three bones in two partitions: the legs (root, leg) and the
    /// torso (spine).
    fn set(motions: Vec<AnimationMotion>) -> Arc<AnimSet> {
        let written = AnimationSet {
            tracks: vec!["root".into(), "leg".into(), "spine".into()],
            parts: vec![
                AnimationPart {
                    name: "legs".into(),
                    bones: vec!["root".into(), "leg".into()],
                },
                AnimationPart {
                    name: "torso".into(),
                    bones: vec!["spine".into()],
                },
            ],
            motions,
        };
        Arc::new(AnimSet::read(&write_nanim(&written)).unwrap())
    }

    fn skeleton() -> Arc<Skeleton> {
        let bone = |name: &str, parent: i32, x: f32| MeshBone {
            name: name.to_owned(),
            parent,
            position: [x, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
        };
        Arc::new(Skeleton::of(&[
            bone("Root", -1, 0.0),
            bone("Leg", 0, 10.0),
            bone("Spine", 0, 20.0),
        ]))
    }

    fn run(animator: &mut Animator, seconds: f32) {
        for _ in 0..(seconds / DT).round() as usize {
            animator.update(DT);
        }
    }

    #[test]
    fn a_set_is_read_as_it_was_written() {
        let read = set(vec![
            motion("Walk", 0, 0, 31, 90.0, 100.0),
            motion("still", ALL_PARTS, MOTION_STOP_AT_END, 1, 30.0, 5.0),
        ]);
        assert_eq!(read.fps, 30.0);
        assert_eq!(read.tracks, ["root", "leg", "spine"]);
        assert_eq!(
            read.parts[0],
            AnimPart {
                name: "legs".into(),
                tracks: vec![0, 1]
            }
        );
        assert_eq!(read.parts[1].tracks, [2]);
        assert_eq!(read.find("WALK"), Some(0));
        assert_eq!(read.find("run"), None);
        let walk = &read.motions[0];
        assert_eq!((walk.frames, walk.part_or_bone, walk.accrue), (31, 0, 2.0));
        assert!(walk.loops() && near(walk.length(), 31.0 / 30.0));
        assert!(!read.motions[1].loops());
        // Not a .nanim, a version from the future, and a file cut short.
        let bytes = write_nanim(&AnimationSet::default());
        assert!(AnimSet::read(b"junk").is_err());
        let mut future = bytes.clone();
        future[4] = 9;
        assert!(AnimSet::read(&future).unwrap_err().contains("version"));
        let whole = write_nanim(&AnimationSet {
            tracks: vec!["root".into()],
            ..AnimationSet::default()
        });
        assert!(
            AnimSet::read(&whole[..whole.len() - 3])
                .unwrap_err()
                .contains("truncated")
        );
    }

    #[test]
    fn keys_are_interpolated_and_wrap() {
        let read = set(vec![
            motion("walk", 0, 0, 31, 90.0, 100.0),
            motion("still", ALL_PARTS, 0, 1, 30.0, 5.0),
        ]);
        // Half a second in: frame 15 of 30.
        let key = read.sample(0, 0, 0.5);
        assert!(near(angle(key.rotation), 45.0) && near(key.translation[0], 50.0));
        // Between frames 0 and 1.
        let key = read.sample(0, 0, 0.5 / 30.0);
        assert!(near(angle(key.rotation), 1.5) && near(key.translation[0], 100.0 / 60.0));
        // Past the last key, towards the first again.
        let key = read.sample(0, 0, 30.5 / 30.0);
        assert!(near(key.translation[0], 50.0));
        // One key is the same at any time.
        let key = read.sample(1, 2, 7.0);
        assert!(near(angle(key.rotation), 30.0));
        // The short way round, through the same rotation with its sign turned.
        let (a, b) = (turn(10.0), turn(30.0).map(|c| -c));
        assert!(near(angle(slerp(a, b, 0.5)).rem_euclid(360.0), 20.0));
    }

    #[test]
    fn a_looping_blend_wraps_a_frame_early_and_a_stopping_one_holds() {
        let mut blend = Blend {
            set: 0,
            motion: 0,
            part: Some(0),
            fx_bones: None,
            id: 1,
            time: 0.0,
            time_total: 1.0,
            amount: 1.0,
            accrue_rate: 2.0,
            falloff_rate: 2.0,
            power: 1.0,
            speed: 2.0,
            stop_at_end: false,
            at_end: false,
            state: BlendState::Accrue,
        };
        // At twice the speed, 0.45 s in is 0.9: not yet the end.
        assert!(!blend.update_time(0.45) && near(blend.time, 0.9));
        // 1.0 is past the last frame (1 - 1/30): back by that much.
        assert!(!blend.update_time(0.05));
        assert!(near(blend.time, 1.0 - (1.0 - 1.0 / 30.0 - 1e-4)));
        blend.stop_at_end = true;
        blend.time = 0.9;
        assert!(blend.update_time(0.05) && blend.at_end);
        assert!(near(blend.time, 1.0 - 1.0 / 30.0 - 1e-4));
    }

    #[test]
    fn motions_play_on_their_partitions_and_fade() {
        let motions = set(vec![
            motion("walk", 0, 0, 31, 90.0, 0.0),
            motion("aim", 1, 0, 31, -60.0, 0.0),
            motion("run", 0, 0, 31, 0.0, 0.0),
        ]);
        let mut animator = Animator::new(skeleton(), vec![motions]);
        assert_eq!(animator.part_count(), 2);
        // Nothing playing is the bind pose.
        assert_eq!(animator.pose(), animator.skeleton().rest);
        assert!(animator.play("WALK") && !animator.play("crawl"));
        assert_eq!(animator.motion_name(0), Some("walk"));
        assert_eq!(animator.motion_name(1), None);
        assert!(near(animator.motion_length("walk").unwrap(), 31.0 / 30.0));
        // A single motion moves the whole body, at once.
        run(&mut animator, 0.5);
        let pose = animator.pose();
        assert!(near(angle(pose[1].rotation), 45.0) && near(angle(pose[2].rotation), 45.0));
        // The torso gets its own; the legs keep theirs.
        animator.play("aim");
        run(&mut animator, 0.25);
        let pose = animator.pose();
        assert!(
            near(angle(pose[1].rotation), 67.5),
            "{}",
            angle(pose[1].rotation)
        );
        assert!(
            near(angle(pose[2].rotation), -15.0),
            "{}",
            angle(pose[2].rotation)
        );
        // Asked for again, a cycle carries on.
        animator.play("walk");
        assert_eq!(animator.blends.len(), 2);
        // Another motion on the legs fades in over half a second (accrue 2)
        // as the walk fades out.
        animator.play("run");
        assert_eq!(animator.blends.len(), 3);
        run(&mut animator, 0.25);
        let (walk, run_) = (&animator.blends[0], &animator.blends[2]);
        assert!(near(walk.amount, 0.5) && (run_.amount - 0.5).abs() < 1e-3);
        // Halfway between the walk's turn and the run's none.
        let (walk_now, mixed) = (walk.time, angle(animator.pose()[1].rotation));
        assert!(near(mixed, 90.0 * walk_now * 30.0 / 30.0 * 0.5), "{mixed}");
        run(&mut animator, 0.3);
        assert_eq!(animator.blends.len(), 2);
        assert_eq!(animator.motion_name(0), Some("run"));
    }

    #[test]
    fn a_motion_marked_not_to_mix_takes_over_at_once() {
        let motions = set(vec![
            motion("walk", 0, 0, 31, 90.0, 0.0),
            motion("hit", 0, MOTION_NO_MIX | MOTION_STOP_AT_END, 16, 10.0, 0.0),
        ]);
        let mut animator = Animator::new(skeleton(), vec![motions]);
        animator.play("walk");
        run(&mut animator, 0.5);
        animator.play("hit");
        assert_eq!(animator.blends.len(), 1);
        assert_eq!(animator.blends[0].amount, 1.0);
        // It holds its last frame, and starts again when asked for again.
        run(&mut animator, 2.0);
        assert!(animator.blends[0].at_end);
        assert!(near(
            angle(animator.pose()[1].rotation),
            10.0 * (15.0 - 0.003) / 15.0
        ));
        let id = animator.blends[0].id;
        animator.play("hit");
        assert!(animator.blends[0].id != id && animator.blends[0].time == 0.0);
    }

    #[test]
    fn an_fx_rises_to_its_power_and_falls_away() {
        let mut flinch = motion("flinch", 2, MOTION_FX, 31, 40.0, 0.0);
        flinch.power = 0.5;
        flinch.accrue = 4.0;
        flinch.falloff = 4.0;
        let motions = set(vec![motion("stand", ALL_PARTS, 0, 2, 0.0, 0.0), flinch]);
        let mut animator = Animator::new(skeleton(), vec![motions]);
        animator.play("stand");
        run(&mut animator, 1.0);
        animator.play("flinch");
        let fx = animator.blends.last().unwrap();
        // On its bone (the spine) and below, not the legs.
        assert_eq!(**fx.fx_bones.as_ref().unwrap(), [false, false, true]);
        // Up to its power in a quarter second (4 x 0.5 a second)...
        run(&mut animator, 0.1);
        assert!((animator.blends.last().unwrap().amount - 0.2).abs() < 1e-3);
        let pose = animator.pose();
        assert!(angle(pose[2].rotation) > 0.5 && near(angle(pose[1].rotation), 0.0));
        run(&mut animator, 0.15);
        assert_eq!(animator.blends.last().unwrap().state, BlendState::Falloff);
        // ... and down again, then gone.
        run(&mut animator, 0.3);
        assert_eq!(animator.blends.len(), 2);
        assert!(near(angle(animator.pose()[2].rotation), 0.0));
    }

    #[test]
    fn a_root_mover_carries_the_object() {
        let motions = set(vec![
            motion("stand", ALL_PARTS, 0, 2, 0.0, 0.0),
            motion(
                "climb",
                ALL_PARTS,
                MOTION_ROOT_MOVER | MOTION_STOP_AT_END,
                31,
                90.0,
                300.0,
            ),
        ]);
        let mut animator = Animator::new(skeleton(), vec![motions]);
        animator.play("stand");
        assert!(!animator.take_root_started() && animator.root_key().is_none());
        animator.play("climb");
        assert!(animator.take_root_started() && !animator.take_root_started());
        run(&mut animator, 0.5);
        // The object has the root's pose; the root bone itself stays put.
        let root = animator.root_key().unwrap();
        assert!(near(root.translation[0], 150.0) && near(angle(root.rotation), 45.0));
        assert_eq!(animator.pose()[0], Key::IDENTITY);
        assert!(near(animator.pose()[1].translation[0], 150.0));
        // Another motion takes over: once the climb has faded, the object
        // stays where it got to.
        animator.play("stand");
        run(&mut animator, 1.0);
        assert!(animator.root_key().is_none());
        assert_eq!(animator.pose()[0].translation, [0.0; 3]);
    }

    #[test]
    fn the_last_set_with_a_name_wins() {
        let first = set(vec![motion("idle", ALL_PARTS, 0, 31, 10.0, 0.0)]);
        let second = set(vec![motion("idle", ALL_PARTS, 0, 31, 50.0, 0.0)]);
        let mut animator = Animator::new(skeleton(), vec![first, second]);
        animator.play("idle");
        run(&mut animator, 0.5);
        assert!(near(angle(animator.pose()[1].rotation), 25.0));
    }

    #[test]
    fn idles_walks_and_deaths_are_found() {
        let stalker = set(vec![
            motion("norm_idle_0", 0, 0, 2, 0.0, 0.0),
            motion("norm_torso_0_idle_0", 1, 0, 2, 0.0, 0.0),
            motion("norm_walk_fwd_0", 0, 0, 2, 0.0, 0.0),
            motion("norm_torso_0_walk_0", 1, 0, 2, 0.0, 0.0),
            motion("cr_death_03", ALL_PARTS, MOTION_STOP_AT_END, 2, 0.0, 0.0),
            motion("norm_death_2", ALL_PARTS, MOTION_STOP_AT_END, 2, 0.0, 0.0),
            motion("norm_death_0", ALL_PARTS, MOTION_STOP_AT_END, 2, 0.0, 0.0),
            motion("norm_dead_0", ALL_PARTS, 0, 2, 0.0, 0.0),
        ]);
        let mut animator = Animator::new(skeleton(), vec![stalker]);
        assert_eq!(animator.pick_idle(0), Some("norm_idle_0"));
        assert_eq!(animator.pick_idle(1), Some("norm_torso_0_idle_0"));
        animator.play_idle();
        assert_eq!(animator.blends.len(), 2);
        assert!(animator.play_move(false) && !animator.play_move(true));
        assert_eq!(animator.motion_name(1), Some("norm_torso_0_walk_0"));
        assert!(animator.play_death());
        assert_eq!(animator.motion_name(0), Some("norm_death_0"));
        // A prop: whatever its set marks as its idle, or names so, or has.
        let prop = set(vec![
            motion("open", ALL_PARTS, 0, 2, 0.0, 0.0),
            motion("sway_idle", ALL_PARTS, 0, 2, 0.0, 0.0),
        ]);
        let mut animator = Animator::new(skeleton(), vec![prop]);
        assert_eq!(animator.pick_idle(0), Some("sway_idle"));
        // One idle for both partitions is started once.
        assert!(!animator.play_or_idle("nothing"));
        assert_eq!(animator.blends.len(), 2);
        assert!(animator.blends.iter().all(|b| b.motion == 1));
        let only = set(vec![motion("spin", ALL_PARTS, 0, 2, 0.0, 0.0)]);
        assert_eq!(
            Animator::new(skeleton(), vec![only]).pick_idle(0),
            Some("spin")
        );
    }

    #[test]
    fn a_models_sets_are_the_ones_it_refers_to() {
        assert_eq!(
            model_key(" Actors\\Stalker\\stalker_1.ogf "),
            "meshes/actors/stalker/stalker_1"
        );
        assert_eq!(model_key("meshes/a/b.nmesh"), "meshes/a/b");
        let index = ModelIndex::parse(
            r#"{"models": {
                "meshes/actors/stalker/stalker_1": {"skinned": true, "motions": "actors\\stalker_animation,actors\\hero\\*.omf,actors\\missing"},
                "meshes/dynamics/flag": {"skinned": true},
                "meshes/dynamics/box": {"skinned": false},
                "meshes/dynamics/pipe": {"skinned": true}}}"#,
            r#"{"sets": {"meshes/actors/stalker_animation": {}, "meshes/actors/hero/b": {},
                "meshes/actors/hero/a": {}, "meshes/dynamics/flag": {}}}"#,
        );
        assert!(index.is_animated("actors\\stalker\\stalker_1"));
        assert!(index.is_animated("dynamics\\flag.ogf"));
        assert!(!index.is_animated("dynamics\\box") && !index.is_animated("dynamics\\pipe"));
        assert!(!index.is_animated("dynamics\\nothing"));
        assert_eq!(
            index.set_keys("actors\\stalker\\stalker_1"),
            [
                "meshes/actors/stalker_animation",
                "meshes/actors/hero/a",
                "meshes/actors/hero/b"
            ]
        );
        // Its own motions, when it refers to none.
        assert_eq!(index.set_keys("dynamics\\flag"), ["meshes/dynamics/flag"]);
        assert!(index.set_keys("dynamics\\pipe").is_empty());
    }

    #[test]
    fn sets_are_read_once_and_shared() {
        let game = std::env::temp_dir().join(format!("noolith-anims-{}", std::process::id()));
        std::fs::create_dir_all(game.join("meshes/dynamics")).unwrap();
        let written = AnimationSet {
            tracks: vec!["root".into()],
            ..AnimationSet::default()
        };
        std::fs::write(
            game.join("meshes/dynamics/flag.nanim"),
            write_nanim(&written),
        )
        .unwrap();
        std::fs::write(game.join("meshes/dynamics/torn.nanim"), b"junk").unwrap();
        let index = ModelIndex::parse(
            r#"{"models": {"meshes/dynamics/flag": {"skinned": true}, "meshes/dynamics/torn": {"skinned": true}}}"#,
            r#"{"sets": {"meshes/dynamics/flag": {}, "meshes/dynamics/torn": {}}}"#,
        );
        let (mut sets, mut problems) = (AnimSets::default(), Vec::new());
        let first = sets.load(&game, &index, "dynamics\\flag", &mut problems);
        let again = sets.load(&game, &index, "dynamics\\flag", &mut problems);
        assert!(first.len() == 1 && Arc::ptr_eq(&first[0], &again[0]));
        assert!(
            sets.load(&game, &index, "dynamics\\torn", &mut problems)
                .is_empty()
        );
        assert!(
            sets.load(&game, &index, "dynamics\\torn", &mut problems)
                .is_empty()
        );
        std::fs::remove_dir_all(&game).ok();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("meshes/dynamics/torn"));
    }
}
