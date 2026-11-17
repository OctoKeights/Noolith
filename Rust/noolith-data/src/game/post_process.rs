//! Post-process effectors. The port of
//! `Converter/NoolithData/src/Game/PostProcess.cpp` (OpenXRay
//! xrCore/Animation/Envelope and interp.cpp, xrCore/PostProcess,
//! xrGame/PostprocessAnimator and `CCameraManager::UpdatePPEffectors`).
//!
//! It has the .ppe files the games play over the picture (emissions, psi
//! fields, night vision, a hit's flash, fades), their curves, and the sum of
//! the ones playing as the values a renderer applies.

use crate::cpp::{clamp_f32, f32_to_i32, max_f32};
use crate::text::from_game_bytes;
use std::rc::Rc;

// An envelope key's shape.
pub const SHAPE_TCB: u8 = 0;
pub const SHAPE_HERMITE: u8 = 1;
pub const SHAPE_BEZIER: u8 = 2;
pub const SHAPE_LINE: u8 = 3;
pub const SHAPE_STEP: u8 = 4;
pub const SHAPE_BEZIER2: u8 = 5;

// What an envelope does before its first key and after its last.
pub const BEHAVIOR_RESET: i32 = 0;
pub const BEHAVIOR_CONSTANT: i32 = 1;
pub const BEHAVIOR_REPEAT: i32 = 2;
pub const BEHAVIOR_OSCILLATE: i32 = 3;
pub const BEHAVIOR_OFFSET: i32 = 4;
pub const BEHAVIOR_LINEAR: i32 = 5;

/// A key of an envelope.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnvelopeKey {
    pub value: f32,
    pub time: f32,
    pub shape: u8,
    pub tension: f32,
    pub continuity: f32,
    pub bias: f32,
    pub param: [f32; 4],
}

/// `CEnvelope`: a LightWave envelope, a value over time through keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub keys: Vec<EnvelopeKey>,
    pub behavior: [i32; 2],
}

impl Default for Envelope {
    fn default() -> Self {
        Envelope {
            keys: Vec::new(),
            behavior: [BEHAVIOR_CONSTANT, BEHAVIOR_CONSTANT],
        }
    }
}

fn read_bytes<const N: usize>(data: &[u8], pos: &mut usize) -> Option<[u8; N]> {
    let bytes = data.get(*pos..pos.checked_add(N)?)?;
    *pos += N;
    bytes.try_into().ok()
}

fn read_f32(data: &[u8], pos: &mut usize) -> Option<f32> {
    read_bytes(data, pos).map(f32::from_le_bytes)
}

/// `IReader::r_float_q16`.
fn read_q16(data: &[u8], pos: &mut usize, lo: f32, hi: f32) -> Option<f32> {
    read_bytes(data, pos)
        .map(|bytes| f32::from(u16::from_le_bytes(bytes)) * (hi - lo) / 65535.0 + lo)
}

// interp.cpp.

/// Returns `v` brought into lo..hi, and how many times the range it was moved
/// by.
fn range(v: f32, lo: f32, hi: f32) -> (f32, i32) {
    let r = hi - lo;
    if r == 0.0 {
        return (lo, 0);
    }
    let v2 = lo + v - r * (v / r).floor();
    (
        v2,
        f32_to_i32((v2 - v) / r + if v2 > v { 0.5 } else { -0.5 }).wrapping_neg(),
    )
}

fn hermite_coefficients(t: f32) -> (f32, f32, f32, f32) {
    let t2 = t * t;
    let t3 = t * t2;
    let h2 = 3.0 * t2 - t3 - t3;
    let h1 = 1.0 - h2;
    let h4 = t3 - t2;
    let h3 = h4 - t2 + t;
    (h1, h2, h3, h4)
}

fn bezier_value(x0: f32, x1: f32, x2: f32, x3: f32, t: f32) -> f32 {
    let t2 = t * t;
    let t3 = t2 * t;
    let c = 3.0 * (x1 - x0);
    let b = 3.0 * (x2 - x1) - c;
    let a = x3 - x0 - c - b;
    a * t3 + b * t2 + c * t + x0
}

fn bezier2_time(x0: f32, x1: f32, x2: f32, x3: f32, time: f32, mut t0: f32, mut t1: f32) -> f32 {
    // X-Ray recurses until the curve's time is within 0.0001. A bound keeps a flat
    // curve from running on.
    let mut t = t0 + (t1 - t0) * 0.5;
    for _ in 0..64 {
        t = t0 + (t1 - t0) * 0.5;
        let v = bezier_value(x0, x1, x2, x3, t);
        if (time - v).abs() <= 0.0001 {
            break;
        }
        if v > time {
            t1 = t;
        } else {
            t0 = t;
        }
    }
    t
}

fn bezier2_value(key0: &EnvelopeKey, key1: &EnvelopeKey, time: f32) -> f32 {
    let x = if key0.shape == SHAPE_BEZIER2 {
        key0.time + key0.param[2]
    } else {
        key0.time + (key1.time - key0.time) / 3.0
    };
    let t = bezier2_time(
        key0.time,
        x,
        key1.time + key1.param[0],
        key1.time,
        time,
        0.0,
        1.0,
    );
    let y = if key0.shape == SHAPE_BEZIER2 {
        key0.value + key0.param[3]
    } else {
        key0.value + key0.param[1] / 3.0
    };
    bezier_value(key0.value, y, key1.param[1] + key1.value, key1.value, t)
}

fn outgoing(key0p: Option<&EnvelopeKey>, key0: &EnvelopeKey, key1: &EnvelopeKey) -> f32 {
    match key0.shape {
        SHAPE_TCB => {
            let a = (1.0 - key0.tension) * (1.0 + key0.continuity) * (1.0 + key0.bias);
            let b = (1.0 - key0.tension) * (1.0 - key0.continuity) * (1.0 - key0.bias);
            let d = key1.value - key0.value;
            match key0p {
                Some(key0p) => {
                    (key1.time - key0.time) / (key1.time - key0p.time)
                        * (a * (key0.value - key0p.value) + b * d)
                }
                None => b * d,
            }
        }
        SHAPE_LINE => {
            let d = key1.value - key0.value;
            match key0p {
                Some(key0p) => {
                    (key1.time - key0.time) / (key1.time - key0p.time)
                        * (key0.value - key0p.value + d)
                }
                None => d,
            }
        }
        SHAPE_BEZIER | SHAPE_HERMITE => {
            let mut out = key0.param[1];
            if let Some(key0p) = key0p {
                out *= (key1.time - key0.time) / (key1.time - key0p.time);
            }
            out
        }
        SHAPE_BEZIER2 => {
            let out = key0.param[3] * (key1.time - key0.time);
            if key0.param[2].abs() > 1e-5 {
                out / key0.param[2]
            } else {
                out * 1e5
            }
        }
        _ => 0.0,
    }
}

fn incoming(key0: &EnvelopeKey, key1: &EnvelopeKey, key1n: Option<&EnvelopeKey>) -> f32 {
    match key1.shape {
        SHAPE_LINE => {
            let d = key1.value - key0.value;
            match key1n {
                Some(key1n) => {
                    (key1.time - key0.time) / (key1n.time - key0.time)
                        * (key1n.value - key1.value + d)
                }
                None => d,
            }
        }
        SHAPE_TCB => {
            let a = (1.0 - key1.tension) * (1.0 - key1.continuity) * (1.0 + key1.bias);
            let b = (1.0 - key1.tension) * (1.0 + key1.continuity) * (1.0 - key1.bias);
            let d = key1.value - key0.value;
            match key1n {
                Some(key1n) => {
                    (key1.time - key0.time) / (key1n.time - key0.time)
                        * (b * (key1n.value - key1.value) + a * d)
                }
                None => a * d,
            }
        }
        SHAPE_BEZIER | SHAPE_HERMITE => {
            let mut into = key1.param[0];
            if let Some(key1n) = key1n {
                into *= (key1.time - key0.time) / (key1n.time - key0.time);
            }
            into
        }
        SHAPE_BEZIER2 => {
            let into = key1.param[1] * (key1.time - key0.time);
            if key1.param[0].abs() > 1e-5 {
                into / key1.param[0]
            } else {
                into * 1e5
            }
        }
        _ => 0.0,
    }
}

impl Envelope {
    /// `CEnvelope::Load_2` from data at `pos`, which is moved past it. Returns
    /// false if the data ends early, with the keys there was room for read.
    pub fn load(&mut self, data: &[u8], pos: &mut usize) -> bool {
        self.keys.clear();
        let Some([pre]) = read_bytes::<1>(data, pos) else {
            return false;
        };
        let Some([post]) = read_bytes::<1>(data, pos) else {
            return false;
        };
        let Some(count) = read_bytes::<2>(data, pos) else {
            return false;
        };
        self.behavior = [i32::from(pre), i32::from(post)];
        self.keys = vec![EnvelopeKey::default(); usize::from(u16::from_le_bytes(count))];
        for k in &mut self.keys {
            // `st_Key::Load_2`.
            let Some(value) = read_f32(data, pos) else {
                return false;
            };
            k.value = value;
            let Some(time) = read_f32(data, pos) else {
                return false;
            };
            k.time = time;
            let Some([shape]) = read_bytes::<1>(data, pos) else {
                return false;
            };
            k.shape = shape;
            if k.shape != SHAPE_STEP {
                for packed in [&mut k.tension, &mut k.continuity, &mut k.bias]
                    .into_iter()
                    .chain(k.param.iter_mut())
                {
                    let Some(v) = read_q16(data, pos, -32.0, 32.0) else {
                        return false;
                    };
                    *packed = v;
                }
            }
        }
        true
    }

    /// Returns the last key's time less the first's.
    pub fn length(&self) -> f32 {
        match (self.keys.first(), self.keys.last()) {
            (Some(first), Some(last)) => last.time - first.time,
            _ => 0.0,
        }
    }

    /// `evalEnvelope`.
    pub fn evaluate(&self, mut time: f32) -> f32 {
        let keys = &self.keys;
        if keys.is_empty() {
            return 0.0;
        }
        if keys.len() == 1 {
            return keys[0].value;
        }
        let count = keys.len();
        let first = &keys[0];
        let last = &keys[count - 1];
        let mut offset = 0.0f32;
        let before = time < first.time;
        if before || time > last.time {
            match self.behavior[if before { 0 } else { 1 }] {
                BEHAVIOR_RESET => return 0.0,
                BEHAVIOR_CONSTANT => return if before { first.value } else { last.value },
                BEHAVIOR_REPEAT => time = range(time, first.time, last.time).0,
                BEHAVIOR_OSCILLATE => {
                    let (wrapped, wraps) = range(time, first.time, last.time);
                    time = wrapped;
                    if wraps % 2 != 0 {
                        time = last.time - first.time - time;
                    }
                }
                BEHAVIOR_OFFSET => {
                    let (wrapped, wraps) = range(time, first.time, last.time);
                    time = wrapped;
                    offset = wraps as f32 * (last.value - first.value);
                }
                BEHAVIOR_LINEAR => {
                    return if before {
                        outgoing(None, first, &keys[1]) / (keys[1].time - first.time)
                            * (time - first.time)
                            + first.value
                    } else {
                        incoming(&keys[count - 2], last, None) / (last.time - keys[count - 2].time)
                            * (time - last.time)
                            + last.value
                    };
                }
                _ => {}
            }
        }
        let mut k = 0usize;
        while k + 2 < count && time > keys[k + 1].time {
            k += 1;
        }
        let key0 = &keys[k];
        let key1 = &keys[k + 1];
        let key0p = if k > 0 { Some(&keys[k - 1]) } else { None };
        let key1n = keys.get(k + 2);
        if time == key0.time {
            return key0.value + offset;
        }
        if time == key1.time || key1.time == key0.time {
            return key1.value + offset;
        }
        let t = (time - key0.time) / (key1.time - key0.time);
        match key1.shape {
            SHAPE_TCB | SHAPE_BEZIER | SHAPE_HERMITE => {
                let out = outgoing(key0p, key0, key1);
                let into = incoming(key0, key1, key1n);
                let (h1, h2, h3, h4) = hermite_coefficients(t);
                h1 * key0.value + h2 * key1.value + h3 * out + h4 * into + offset
            }
            SHAPE_BEZIER2 => bezier2_value(key0, key1, time) + offset,
            SHAPE_LINE => key0.value + t * (key1.value - key0.value) + offset,
            SHAPE_STEP => key0.value + offset,
            _ => offset,
        }
    }
}

/// `SPPInfo`: what a renderer applies to the picture.
#[derive(Clone, Debug, PartialEq)]
pub struct PostProcessInfo {
    pub blur: f32,
    pub gray: f32,
    pub duality_h: f32,
    pub duality_v: f32,
    pub noise_intensity: f32,
    pub noise_grain: f32,
    pub noise_fps: f32,
    /// The picture times this, times 2.
    pub color_base: [f32; 3],
    /// The grey picture's weights.
    pub color_gray: [f32; 3],
    pub color_add: [f32; 3],
    /// `cm_tex1`.
    pub color_map1: String,
    /// `cm_tex2`.
    pub color_map2: String,
    pub color_map_influence: f32,
    pub color_map_interpolate: f32,
}

impl Default for PostProcessInfo {
    fn default() -> Self {
        PostProcessInfo {
            blur: 0.0,
            gray: 0.0,
            duality_h: 0.0,
            duality_v: 0.0,
            noise_intensity: 0.0,
            noise_grain: 1.0,
            noise_fps: 10.0,
            color_base: [0.5; 3],
            color_gray: [0.333; 3],
            color_add: [0.0; 3],
            color_map1: String::new(),
            color_map2: String::new(),
            color_map_influence: 0.0,
            color_map_interpolate: 0.0,
        }
    }
}

impl PostProcessInfo {
    /// Returns whether nothing changed (`pp_identity`). The usual `epsilon` is
    /// 1e-4.
    pub fn is_identity(&self, epsilon: f32) -> bool {
        let identity = PostProcessInfo::default();
        let same = |a: f32, b: f32| (a - b).abs() <= epsilon;
        for i in 0..3 {
            if !same(self.color_base[i], identity.color_base[i])
                || !same(self.color_gray[i], identity.color_gray[i])
                || !same(self.color_add[i], identity.color_add[i])
            {
                return false;
            }
        }
        same(self.blur, 0.0)
            && same(self.gray, 0.0)
            && same(self.duality_h, 0.0)
            && same(self.duality_v, 0.0)
            && same(self.noise_intensity, 0.0)
            && (self.color_map1.is_empty() || same(self.color_map_influence, 0.0))
    }
}

/// `BasicPostProcessAnimator`: a .ppe file's eleven curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostProcessAnimation {
    base: [Envelope; 3],
    add: [Envelope; 3],
    gray_color: [Envelope; 3],
    gray: Envelope,
    blur: Envelope,
    duality_h: Envelope,
    duality_v: Envelope,
    noise_intensity: Envelope,
    noise_grain: Envelope,
    noise_fps: Envelope,
    color_map_influence: Envelope,
    color_map: String,
    length: f32,
}

impl PostProcessAnimation {
    /// Reads a .ppe file's bytes. Returns false if it isn't one.
    pub fn load(&mut self, data: &[u8]) -> bool {
        // `BasicPostProcessAnimator::Load`: the version, then the base, add and grey
        // colours (a float and three envelopes each), then the seven values, and from
        // version 2 the colour map's too.
        let mut pos = 0usize;
        let Some(version) = read_bytes(data, &mut pos).map(u32::from_le_bytes) else {
            return false;
        };
        if version == 0 || version > 16 {
            return false;
        }
        for color in [&mut self.base, &mut self.add, &mut self.gray_color] {
            if read_f32(data, &mut pos).is_none() {
                // The colour's base value, which nothing uses.
                return false;
            }
            for envelope in color.iter_mut() {
                if !envelope.load(data, &mut pos) {
                    return false;
                }
            }
        }
        for envelope in [
            &mut self.gray,
            &mut self.blur,
            &mut self.duality_h,
            &mut self.duality_v,
            &mut self.noise_intensity,
            &mut self.noise_grain,
            &mut self.noise_fps,
        ] {
            if !envelope.load(data, &mut pos) {
                return false;
            }
        }
        self.color_map.clear();
        self.color_map_influence = Envelope::default();
        if version >= 2 {
            if !self.color_map_influence.load(data, &mut pos) {
                return false;
            }
            let name = &data[pos..];
            self.color_map =
                from_game_bytes(&name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())]);
        }
        self.length = 0.0;
        for envelope in self
            .base
            .iter()
            .chain(&self.add)
            .chain(&self.gray_color)
            .chain([
                &self.gray,
                &self.blur,
                &self.duality_h,
                &self.duality_v,
                &self.noise_intensity,
                &self.noise_grain,
                &self.noise_fps,
                &self.color_map_influence,
            ])
        {
            self.length = max_f32(self.length, envelope.length());
        }
        true
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    /// Returns the curves at a time (`BasicPostProcessAnimator::Update`), with
    /// `CPostprocessAnimator::Process`'s defaults for the curves without keys.
    pub fn evaluate(&self, time: f32) -> PostProcessInfo {
        let identity = PostProcessInfo::default();
        let mut out = PostProcessInfo::default();
        for i in 0..3 {
            // `CPostprocessAnimator::Process`: the colours are stored about the identity.
            out.color_base[i] = self.base[i].evaluate(time) + identity.color_base[i];
            out.color_gray[i] = self.gray_color[i].evaluate(time) + identity.color_gray[i];
            out.color_add[i] = self.add[i].evaluate(time) + identity.color_add[i];
        }
        out.gray = self.gray.evaluate(time);
        out.blur = self.blur.evaluate(time);
        out.duality_h = self.duality_h.evaluate(time);
        out.duality_v = self.duality_v.evaluate(time);
        out.noise_intensity = if self.noise_intensity.keys.is_empty() {
            identity.noise_intensity
        } else {
            self.noise_intensity.evaluate(time)
        };
        out.noise_grain = if self.noise_grain.keys.is_empty() {
            identity.noise_grain
        } else {
            self.noise_grain.evaluate(time)
        };
        out.noise_fps = if self.noise_fps.keys.is_empty() {
            identity.noise_fps
        } else {
            self.noise_fps.evaluate(time) * 100.0
        };
        out.color_map1 = self.color_map.clone();
        out.color_map_influence = self.color_map_influence.evaluate(time);
        out
    }
}

#[derive(Clone, Debug)]
struct Effector {
    id: i32,
    animation: Rc<PostProcessAnimation>,
    cyclic: bool,
    stopping: bool,
    life_time: f32,
    start_time: f32,
    factor: f32,
    dest_factor: f32,
    factor_speed: f32,
}

/// The post-process effectors playing (the actor's `CCameraManager`), by the
/// scripts' ids (`level.add_pp_effector`, `remove_pp_effector`,
/// `set_pp_effector_factor`).
#[derive(Clone, Debug, Default)]
pub struct PostProcessEffectors {
    effectors: Vec<Effector>,
    current: PostProcessInfo,
}

impl PostProcessEffectors {
    /// `AddPPEffector`: one with the id already there goes first.
    pub fn add(&mut self, id: i32, animation: Option<Rc<PostProcessAnimation>>, cyclic: bool) {
        self.remove(id);
        let Some(animation) = animation else { return };
        self.effectors.push(Effector {
            id,
            cyclic,
            stopping: false,
            life_time: if cyclic { 100000.0 } else { animation.length() },
            start_time: -1.0,
            factor: 1.0,
            dest_factor: 1.0,
            factor_speed: 1.0,
            animation,
        });
    }

    /// `level.remove_pp_effector`: it fades out at the speed, in a second at 1
    /// (`CPostprocessAnimator::Stop(1)`). Returns false if there's none.
    pub fn stop(&mut self, id: i32, speed: f32) -> bool {
        let Some(e) = self.find_mut(id) else {
            return false;
        };
        if !e.stopping {
            e.stopping = true;
            e.factor_speed = speed;
        }
        true
    }

    /// `RemovePPEffector`: gone at once.
    pub fn remove(&mut self, id: i32) {
        self.effectors.retain(|e| e.id != id);
    }

    /// `level.set_pp_effector_factor(id, f, speed)`: towards f at the speed
    /// (`SetDesiredFactor`).
    pub fn set_desired_factor(&mut self, id: i32, factor: f32, speed: f32) -> bool {
        let Some(e) = self.find_mut(id) else {
            return false;
        };
        e.dest_factor = factor;
        e.factor_speed = speed;
        true
    }

    /// `level.set_pp_effector_factor(id, f)`: f at once (`SetCurrentFactor`).
    pub fn set_current_factor(&mut self, id: i32, factor: f32) -> bool {
        let Some(e) = self.find_mut(id) else {
            return false;
        };
        e.factor = factor;
        e.dest_factor = factor;
        true
    }

    pub fn has(&self, id: i32) -> bool {
        self.effectors.iter().any(|e| e.id == id)
    }

    pub fn count(&self) -> usize {
        self.effectors.len()
    }

    pub fn current(&self) -> &PostProcessInfo {
        &self.current
    }

    fn find_mut(&mut self, id: i32) -> Option<&mut Effector> {
        self.effectors.iter_mut().find(|e| e.id == id)
    }

    /// Runs a frame (`UpdatePPEffectors`): each effector's curves at its time,
    /// weighed by its factor and summed over the identity. Those that have ended (a
    /// one-shot's length, a fade to nothing) go.
    pub fn update(&mut self, time_global: f32, dt: f32) -> &PostProcessInfo {
        let identity = PostProcessInfo::default();
        let mut sum = PostProcessInfo::default();
        let mut any = false;
        let mut at = 0;
        while at < self.effectors.len() {
            let e = &mut self.effectors[at];
            // `CPostprocessAnimator::Valid` and `Process`.
            if e.cyclic {
                e.life_time = 100000.0;
            }
            let mut alive = e.cyclic || e.life_time > 0.0;
            if alive {
                e.life_time -= dt;
                if e.start_time < 0.0 {
                    e.start_time = time_global;
                }
                let length = e.animation.length();
                if e.cyclic && time_global - e.start_time > length {
                    e.start_time += length;
                }
                let to = e.animation.evaluate(time_global - e.start_time);
                if e.stopping {
                    e.factor -= dt * e.factor_speed;
                } else {
                    e.factor += e.factor_speed * dt * (e.dest_factor - e.factor);
                }
                e.factor = clamp_f32(e.factor, 0.0001, 1.0);
                let f = e.factor;
                // `SPPInfo::lerp` from the identity, summed as `CCameraManager` does (add, then
                // less the identity).
                sum.duality_h += to.duality_h * f;
                sum.duality_v += to.duality_v * f;
                sum.gray += to.gray * f;
                sum.blur += to.blur * f;
                sum.noise_intensity = max_f32(sum.noise_intensity, to.noise_intensity);
                sum.noise_grain = if any {
                    max_f32(sum.noise_grain, to.noise_grain)
                } else {
                    to.noise_grain
                };
                sum.noise_fps = if any {
                    max_f32(sum.noise_fps, to.noise_fps)
                } else {
                    to.noise_fps
                };
                for i in 0..3 {
                    sum.color_base[i] += (to.color_base[i] - identity.color_base[i]) * f;
                    sum.color_gray[i] += (to.color_gray[i] - identity.color_gray[i]) * f;
                    sum.color_add[i] += (to.color_add[i] - identity.color_add[i]) * f;
                }
                if !to.color_map1.is_empty() {
                    let influence = to.color_map_influence * f;
                    if !sum.color_map1.is_empty() {
                        sum.color_map2 = to.color_map1;
                        let total = sum.color_map_influence + influence;
                        sum.color_map_interpolate = if total > 0.0 {
                            1.0 - sum.color_map_influence / total
                        } else {
                            0.0
                        };
                    } else {
                        sum.color_map1 = to.color_map1;
                        sum.color_map_interpolate = 0.0;
                    }
                    sum.color_map_influence = max_f32(sum.color_map_influence, influence);
                }
                any = true;
                if (e.factor - 0.0001).abs() < 1e-5 {
                    alive = false; // faded to nothing
                }
            }
            if alive {
                at += 1;
            } else {
                self.effectors.remove(at);
            }
        }
        self.current = if any { sum } else { identity };
        &self.current
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes an envelope of line keys (shape 3, with the seven packed floats zero:
    /// 32768 of 65535 over -32..32).
    fn envelope(file: &mut Vec<u8>, keys: &[(f32, f32)]) {
        file.extend_from_slice(&[1, 1]);
        file.extend_from_slice(&(keys.len() as u16).to_le_bytes());
        for (time, value) in keys {
            file.extend_from_slice(&value.to_le_bytes());
            file.extend_from_slice(&time.to_le_bytes());
            file.push(3);
            for _ in 0..7 {
                file.extend_from_slice(&32768u16.to_le_bytes());
            }
        }
    }

    fn color(file: &mut Vec<u8>, keys: &[(f32, f32)]) {
        file.extend_from_slice(&0.0f32.to_le_bytes());
        for _ in 0..3 {
            envelope(file, keys);
        }
    }

    /// The C++ tests' `TestPostProcess`: a .ppe's curves, and the sum of those
    /// playing.
    #[test]
    fn post_process() {
        let mut file = 2u32.to_le_bytes().to_vec();
        color(&mut file, &[]); // base
        color(&mut file, &[(0.0, 0.0), (2.0, 0.5)]); // add: up to half over two seconds
        color(&mut file, &[]); // grey colour
        envelope(&mut file, &[(0.0, 0.0), (2.0, 1.0)]); // gray
        envelope(&mut file, &[]); // blur
        envelope(&mut file, &[(0.0, 0.02)]); // duality h
        for _ in 0..5 {
            envelope(&mut file, &[]); // the rest, and the colour map's influence
        }
        file.push(0);

        // A .ppe file loads, and its length is its longest curve's. A cut file doesn't
        // load.
        let mut animation = PostProcessAnimation::default();
        assert!(animation.load(&file) && animation.length() == 2.0);
        assert!(
            !PostProcessAnimation::default().load(&file[..20])
                && !PostProcessAnimation::default().load(&[])
        );
        let animation = Rc::new(animation);
        // The curves at a time, with the identity for those without keys.
        let half = animation.evaluate(1.0);
        assert!(
            (half.color_add[0] - 0.25).abs() < 1e-3
                && (half.gray - 0.5).abs() < 1e-3
                && half.color_base[1] == 0.5
                && (half.duality_h - 0.02).abs() < 1e-3
        );
        assert!(half.noise_grain == 1.0 && half.noise_fps == 10.0);
        // The identity changes nothing.
        assert!(PostProcessInfo::default().is_identity(1e-4) && !half.is_identity(1e-4));

        // A TCB envelope curves through its keys and holds its ends, and a repeating
        // one wraps.
        let key = |value: f32, time: f32| EnvelopeKey {
            value,
            time,
            shape: SHAPE_TCB,
            ..EnvelopeKey::default()
        };
        let mut tcb = Envelope {
            keys: vec![key(0.0, 0.0), key(1.0, 1.0), key(0.0, 2.0)],
            ..Envelope::default()
        };
        assert!(
            tcb.evaluate(1.0) == 1.0
                && tcb.evaluate(0.5) > 0.5
                && tcb.evaluate(0.5) < 1.0
                && tcb.evaluate(5.0) == 0.0
        );
        tcb.behavior[1] = BEHAVIOR_REPEAT;
        assert!((tcb.evaluate(3.0) - 1.0).abs() < 1e-4);

        // An effector plays from when it's first updated.
        let mut playing = PostProcessEffectors::default();
        playing.add(7, Some(Rc::clone(&animation)), false);
        playing.update(10.0, 0.0);
        let now = playing.update(11.0, 1.0);
        assert!((now.color_add[2] - 0.25).abs() < 1e-3 && (now.gray - 0.5).abs() < 1e-3);
        // Effectors add up, each by its factor.
        playing.add(8, Some(Rc::clone(&animation)), true);
        playing.set_current_factor(8, 0.5);
        let both = playing.update(11.0, 0.0);
        assert!((both.gray - 0.5).abs() < 1e-3 && (both.duality_h - 0.03).abs() < 1e-3);
        // A one-shot lasts its length and goes at its end, and a cyclic one stays.
        playing.update(12.5, 1.5);
        assert_eq!(playing.count(), 2);
        playing.update(12.6, 0.1);
        assert!(playing.count() == 1 && playing.has(8));
        // A stopped effector fades, and once faded out, it's gone and the picture is
        // itself.
        assert!(playing.stop(8, 1.0) && !playing.stop(99, 1.0));
        playing.update(13.0, 0.4);
        assert!(playing.has(8) && playing.current().duality_h < 0.01);
        playing.update(13.5, 0.5);
        assert!(playing.count() == 0 && playing.update(14.0, 0.5).is_identity(1e-4));
        // A factor moves towards the one wanted at its speed.
        playing.add(9, Some(Rc::clone(&animation)), true);
        playing.set_current_factor(9, 0.0);
        playing.set_desired_factor(9, 1.0, 1.0);
        playing.update(20.0, 0.5);
        let rising = playing.current().duality_h;
        playing.update(20.5, 0.5);
        assert!(
            rising > 0.005
                && playing.current().duality_h > rising
                && playing.current().duality_h < 0.02
        );
        playing.add(9, None, true);
        assert_eq!(playing.count(), 0);
    }
}
