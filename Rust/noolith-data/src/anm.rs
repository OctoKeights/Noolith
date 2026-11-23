//! Object and camera animations (`.anm`), the port of OpenXRay's `COMotion`,
//! `CObjectAnimator` and `CAnimatorCamEffector` (`xrCore/Animation/Motion.cpp`,
//! `xrEngine/ObjectAnimator.cpp`, `xrEngine/EffectorCam.cpp`).
//!
//! Each `.anm` file holds six LightWave envelopes — three position channels
//! `(X, Y, Z)` and three Euler channels `(H, P, B)` in X-Ray space — sampled
//! from `frame_start / fps` to `frame_end / fps`. Scripts play them on the
//! camera (`level.add_cam_effector` in camera-local space, or
//! `level.add_cam_effector2` as a world-space cutscene spline) and on moving
//! anomalies and particles (`CTorridZone`, `particles_object:load_path`).

use crate::chunks::ByteReader;
use crate::game::post_process::{Envelope, EnvelopeKey};
use crate::text::from_game_bytes;
use std::collections::BTreeMap;
use std::rc::Rc;

const EOBJ_CLIP_OMOTION: u32 = 0x1100;

/// A 6-DOF keyframed spline (`COMotion`) read from an `.anm` file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectMotion {
    pub name: String,
    pub frame_start: i32,
    pub frame_end: i32,
    pub fps: f32,
    /// Channels `[PosX, PosY, PosZ, RotH, RotP, RotB]`.
    pub envs: [Envelope; 6],
}

fn slice_bytes<const N: usize>(data: &[u8], pos: &mut usize) -> Option<[u8; N]> {
    let bytes = data.get(*pos..pos.checked_add(N)?)?;
    *pos += N;
    bytes.try_into().ok()
}

fn slice_i32(data: &[u8], pos: &mut usize) -> Option<i32> {
    slice_bytes(data, pos).map(i32::from_le_bytes)
}

fn slice_u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    slice_bytes(data, pos).map(u16::from_le_bytes)
}

fn slice_f32(data: &[u8], pos: &mut usize) -> Option<f32> {
    slice_bytes(data, pos).map(f32::from_le_bytes)
}

fn slice_string_z(data: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    while *pos < data.len() {
        let b = data[*pos];
        *pos += 1;
        if b == 0 || b == b'\n' || b == b'\r' {
            let mut end = *pos - 1;
            if b == b'\r' && data.get(*pos) == Some(&b'\n') {
                *pos += 1;
            }
            if end < start {
                end = start;
            }
            return Some(from_game_bytes(&data[start..end]));
        }
    }
    None
}

/// `CEnvelope::Load_1`: uncompressed version-3 envelope format.
fn load_envelope_v1(env: &mut Envelope, data: &[u8], pos: &mut usize) -> bool {
    env.keys.clear();
    let Some(pre) = slice_i32(data, pos) else {
        return false;
    };
    let Some(post) = slice_i32(data, pos) else {
        return false;
    };
    let Some(count) = slice_i32(data, pos) else {
        return false;
    };
    let remaining = data.len().saturating_sub(*pos);
    if count < 0 || (count as usize) > remaining / 40 {
        return false;
    }
    env.behavior = [pre, post];
    env.keys = vec![EnvelopeKey::default(); count as usize];
    for key in &mut env.keys {
        let Some(value) = slice_f32(data, pos) else {
            return false;
        };
        let Some(time) = slice_f32(data, pos) else {
            return false;
        };
        let Some(shape) = slice_i32(data, pos) else {
            return false;
        };
        let Some(tension) = slice_f32(data, pos) else {
            return false;
        };
        let Some(continuity) = slice_f32(data, pos) else {
            return false;
        };
        let Some(bias) = slice_f32(data, pos) else {
            return false;
        };
        let mut param = [0.0f32; 4];
        for slot in &mut param {
            let Some(v) = slice_f32(data, pos) else {
                return false;
            };
            *slot = v;
        }
        *key = EnvelopeKey {
            value,
            time,
            shape: shape as u8,
            tension,
            continuity,
            bias,
            param,
        };
    }
    true
}

impl ObjectMotion {
    /// Reads an `.anm` file's bytes (`OBJ_OMOTION` chunk `0x1100` or raw stream).
    pub fn load(&mut self, file_bytes: &[u8]) -> bool {
        let reader = ByteReader::new(file_bytes);
        let data = reader
            .chunk(EOBJ_CLIP_OMOTION)
            .map_or(file_bytes, |c| c.data());
        let mut pos = 0usize;
        let Some(name) = slice_string_z(data, &mut pos) else {
            return false;
        };
        let Some(frame_start) = slice_i32(data, &mut pos) else {
            return false;
        };
        let Some(frame_end) = slice_i32(data, &mut pos) else {
            return false;
        };
        let Some(fps) = slice_f32(data, &mut pos) else {
            return false;
        };
        if !fps.is_finite() || fps <= 0.0 {
            return false;
        }
        let Some(vers) = slice_u16(data, &mut pos) else {
            return false;
        };
        self.name = name;
        self.frame_start = frame_start;
        self.frame_end = frame_end;
        self.fps = fps;
        match vers {
            3 => {
                for env in &mut self.envs {
                    if !load_envelope_v1(env, data, &mut pos) {
                        return false;
                    }
                }
                self.envs.swap(3, 4);
            }
            4 | 5 => {
                for env in &mut self.envs {
                    if !env.load(data, &mut pos) {
                        return false;
                    }
                }
                if vers == 4 {
                    self.envs.swap(3, 4);
                }
            }
            _ => return false,
        }
        pos == data.len()
    }

    pub fn min_time(&self) -> f32 {
        self.frame_start as f32 / self.fps
    }

    pub fn max_time(&self) -> f32 {
        self.frame_end as f32 / self.fps
    }

    pub fn duration(&self) -> f32 {
        (self.max_time() - self.min_time()).max(0.0)
    }

    /// Evaluates `(position [x, y, z], rotation [pitch, heading, bank])` at `time`.
    pub fn evaluate(&self, time: f32) -> ([f32; 3], [f32; 3]) {
        let pos = [
            self.envs[0].evaluate(time),
            self.envs[1].evaluate(time),
            self.envs[2].evaluate(time),
        ];
        let rot = [
            self.envs[4].evaluate(time),
            self.envs[3].evaluate(time),
            self.envs[5].evaluate(time),
        ];
        (pos, rot)
    }
}

/// X-Ray camera pose (`SCamEffectorInfo`: right `i`, up `j`, forward `k`, eye `p`, and `fov` in degrees).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub position: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
    /// Vertical FOV override in degrees (`<= 0.0` keeps the player's FOV).
    pub fov: f32,
}

impl Default for CameraPose {
    fn default() -> Self {
        CameraPose {
            position: [0.0, 0.0, 0.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            fov: 0.0,
        }
    }
}

/// Builds X-Ray's `Fmatrix::setXYZi(rx, ry, rz)` = `setHPB(-ry, -rx, -rz)` basis `(i, j, k)`.
pub fn basis_xyz_inv(rot: [f32; 3]) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let (h, p, b) = (-rot[1], -rot[0], -rot[2]);
    let (sh, ch) = h.sin_cos();
    let (sp, cp) = p.sin_cos();
    let (sb, cb) = b.sin_cos();
    let right = [ch * cb - sh * sp * sb, -cp * sb, cb * sh + ch * sp * sb];
    let up = [sp * sh * cb + ch * sb, cp * cb, sh * sb - ch * sp * cb];
    let forward = [-cp * sh, sp, ch * cp];
    (right, up, forward)
}

fn transform_vec(right: [f32; 3], up: [f32; 3], forward: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    [
        right[0] * v[0] + up[0] * v[1] + forward[0] * v[2],
        right[1] * v[0] + up[1] * v[1] + forward[1] * v[2],
        right[2] * v[0] + up[2] * v[1] + forward[2] * v[2],
    ]
}

#[derive(Clone, Debug)]
struct ActiveCamEffector {
    motion: Rc<ObjectMotion>,
    time: f32,
    looped: bool,
    global: bool,
    fov: f32,
}

/// Active `.anm` camera effectors (`CCameraManager`'s `m_EffectorsCam`).
#[derive(Clone, Debug, Default)]
pub struct CameraEffectors {
    active: BTreeMap<i32, ActiveCamEffector>,
}

impl CameraEffectors {
    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn contains(&self, id: i32) -> bool {
        self.active.contains_key(&id)
    }

    pub fn add(&mut self, id: i32, motion: Rc<ObjectMotion>, looped: bool, global: bool, fov: f32) {
        let time = motion.min_time();
        self.active.insert(
            id,
            ActiveCamEffector {
                motion,
                time,
                looped,
                global,
                fov,
            },
        );
    }

    pub fn remove(&mut self, id: i32) -> bool {
        self.active.remove(&id).is_some()
    }

    pub fn clear(&mut self) {
        self.active.clear();
    }

    /// Advances all playing camera effectors by `dt` seconds and returns the IDs
    /// of non-looping effectors that finished this frame.
    pub fn step(&mut self, dt: f32) -> Vec<i32> {
        let mut finished = Vec::new();
        for (&id, eff) in &mut self.active {
            eff.time += dt.max(0.0);
            let min_t = eff.motion.min_time();
            let max_t = eff.motion.max_time();
            if eff.time >= max_t {
                if eff.looped {
                    let span = (max_t - min_t).max(1e-4);
                    eff.time = min_t + (eff.time - min_t).rem_euclid(span);
                } else {
                    eff.time = max_t;
                    finished.push(id);
                }
            }
        }
        for id in &finished {
            self.active.remove(id);
        }
        finished
    }

    /// Applies all active camera effectors onto `base` in X-Ray space.
    pub fn apply(&self, mut base: CameraPose) -> CameraPose {
        for eff in self.active.values() {
            let (pos, rot) = eff.motion.evaluate(eff.time);
            let (ri, uj, fk) = basis_xyz_inv(rot);
            if eff.global {
                base.position = pos;
                base.right = ri;
                base.up = uj;
                base.forward = fk;
                if eff.fov > 0.0 {
                    base.fov = eff.fov;
                }
            } else {
                let (cr, cu, cf) = (base.right, base.up, base.forward);
                let delta = transform_vec(cr, cu, cf, pos);
                base.position = [
                    base.position[0] + delta[0],
                    base.position[1] + delta[1],
                    base.position[2] + delta[2],
                ];
                base.right = transform_vec(cr, cu, cf, ri);
                base.up = transform_vec(cr, cu, cf, uj);
                base.forward = transform_vec(cr, cu, cf, fk);
            }
        }
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::post_process::SHAPE_LINE;

    fn write_env_v2(w: &mut Vec<u8>, keys: &[(f32, f32)]) {
        w.push(1);
        w.push(1);
        w.extend_from_slice(&(keys.len() as u16).to_le_bytes());
        for &(time, val) in keys {
            w.extend_from_slice(&val.to_le_bytes());
            w.extend_from_slice(&time.to_le_bytes());
            w.push(SHAPE_LINE);
            for _ in 0..7 {
                w.extend_from_slice(&32768u16.to_le_bytes());
            }
        }
    }

    fn sample_anm_bytes(vers: u16, end_frame: i32, ch_vals: [f32; 6]) -> Vec<u8> {
        let mut inner = Vec::new();
        inner.extend_from_slice(b"test_cam\0");
        inner.extend_from_slice(&0i32.to_le_bytes());
        inner.extend_from_slice(&end_frame.to_le_bytes());
        inner.extend_from_slice(&30.0f32.to_le_bytes());
        inner.extend_from_slice(&vers.to_le_bytes());
        for &v in &ch_vals {
            write_env_v2(&mut inner, &[(0.0, 0.0), (end_frame as f32 / 30.0, v)]);
        }
        let mut outer = Vec::new();
        outer.extend_from_slice(&EOBJ_CLIP_OMOTION.to_le_bytes());
        outer.extend_from_slice(&(inner.len() as u32).to_le_bytes());
        outer.extend_from_slice(&inner);
        outer
    }

    #[test]
    fn loads_v4_and_v5_anm_and_evaluates_channels() {
        let bytes_v5 = sample_anm_bytes(5, 60, [2.0, 4.0, 6.0, 0.5, -0.25, 0.1]);
        let mut m5 = ObjectMotion::default();
        assert!(m5.load(&bytes_v5));
        assert_eq!(m5.name, "test_cam");
        assert!((m5.duration() - 2.0).abs() < 1e-5);
        let (pos, rot) = m5.evaluate(1.0);
        assert!((pos[0] - 1.0).abs() < 1e-4 && (pos[1] - 2.0).abs() < 1e-4);
        assert!((pos[2] - 3.0).abs() < 1e-4);
        // evaluate returns rot as [pitch, heading, bank] = [envs[4], envs[3], envs[5]].
        assert!((rot[0] - -0.125).abs() < 1e-3);
        assert!((rot[1] - 0.25).abs() < 1e-3);
        assert!((rot[2] - 0.05).abs() < 1e-3);

        // Version 4 stores [PosX, PosY, PosZ, RotP, RotH, RotB] on disk and swaps 3 & 4.
        let bytes_v4 = sample_anm_bytes(4, 30, [1.0, 2.0, 3.0, -0.4, 0.8, 0.2]);
        let mut m4 = ObjectMotion::default();
        assert!(m4.load(&bytes_v4));
        let (_, rot4) = m4.evaluate(1.0);
        assert!((rot4[0] - -0.4).abs() < 1e-3 && (rot4[1] - 0.8).abs() < 1e-3);
    }

    #[test]
    fn local_and_global_camera_effectors_compose_and_complete() {
        let motion = Rc::new({
            let mut m = ObjectMotion::default();
            assert!(m.load(&sample_anm_bytes(5, 30, [1.0, 2.0, 3.0, 0.0, 0.0, 0.0])));
            m
        });
        let mut effs = CameraEffectors::default();
        effs.add(10, motion.clone(), false, false, 0.0);

        // Base camera at (10, 0, 0) facing +X (`right = -Z`, `up = +Y`, `forward = +X`).
        let base = CameraPose {
            position: [10.0, 0.0, 0.0],
            right: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            forward: [1.0, 0.0, 0.0],
            fov: 67.5,
        };
        assert_eq!(effs.step(0.5), Vec::<i32>::new());
        let local = effs.apply(base);
        // Halfway (0.5s): local delta [0.5, 1.0, 1.5] along (right=-Z, up=+Y, forward=+X).
        assert!((local.position[0] - 11.5).abs() < 1e-4);
        assert!((local.position[1] - 1.0).abs() < 1e-4);
        assert!((local.position[2] - -0.5).abs() < 1e-4);
        assert_eq!(local.fov, 67.5);
        assert_eq!(effs.step(0.6), vec![10]);
        assert!(effs.is_empty());

        // Global cutscene spline overrides world pose and vertical FOV.
        effs.add(20, motion, true, true, 45.0);
        assert!(effs.step(1.5).is_empty());
        let global = effs.apply(base);
        assert!((global.position[0] - 0.5).abs() < 1e-3);
        assert_eq!(global.fov, 45.0);
    }
}
