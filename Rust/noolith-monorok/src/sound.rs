//! Spatial 3D & 2D audio on Monorok's [`LiveAudioBridge`]: `.ogg` Vorbis
//! decoding (`SoundCache`), 48 kHz mono PCM resampling, X-Ray distance
//! attenuation + `level.som` polygon transmission, `senvironment.xr` /
//! `level.snd_env` & raycast room-reverb estimation (`ReverbZone3D`),
//! `gamemtl.xr` footsteps, `level.snd_static` emitters, weather `CEnvAmbient`
//! channels, and physics collision sounds. Port of `NoolithSound.cpp` (on
//! `unreal-last`) and `sound.rs` (on `bevy-last`).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

use monorok::audio::{AudioBus, ReverbZone3D};
use monorok::core::Vec3;
use monorok::ecs::{AudioEmitter, Entity, Transform};
use monorok::physics::{JoltWorld, SpatialQueryFilter};
use monorok::{AudioClipBinding, AudioClipId, EngineContext};
use noolith_data::game_materials::GameMaterialLibrary;
use noolith_data::occlusion::{SomMesh, read_som};
use noolith_data::sound::{DecodedSound, SoundParams};
use noolith_data::sound_environment::{
    SoundEnvironmentGeometry, SoundEnvironmentLibrary, to_reverb,
};
use noolith_game::player::Footstep;
use noolith_game::reverb::{self, CEILING_REACH, WALL_REACH, guess_environment};
use noolith_game::sound::{
    AmbientSounds, Footsteps, SoundCache, StaticCommand, StaticSounds, attenuation,
    read_static_sounds,
};
use noolith_game::surfaces::Surfaces;

use crate::environment::LevelEnvironment;
use crate::physics::PhysicsSoundEvent;
use crate::shell::Shell;
use crate::{log_debug, log_warn, space};

/// Output sample rate expected by [`EngineContext::register_audio_pcm_48k`].
pub const MONOROK_SAMPLE_RATE: u32 = 48_000;

/// Submix category scaling volume against `Settings.ini`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SoundCategory {
    #[default]
    Sfx,
    Ambient,
    Footstep,
    Music,
    Ui,
}

/// Request to play a 2D or 3D sound clip.
#[derive(Clone, Debug)]
pub struct PlaySound {
    pub sound: String,
    pub at: Option<Vec3>,
    pub volume: f32,
    pub pitch: f32,
    pub looped: bool,
    pub owner: Option<u64>,
    pub distances: Option<(f32, f32)>,
    pub category: SoundCategory,
}

impl PlaySound {
    #[must_use]
    pub fn sfx_2d(sound: impl Into<String>, volume: f32) -> Self {
        Self {
            sound: sound.into(),
            at: None,
            volume,
            pitch: 1.0,
            looped: false,
            owner: None,
            distances: None,
            category: SoundCategory::Sfx,
        }
    }

    #[must_use]
    pub fn at(sound: impl Into<String>, pos: Vec3) -> Self {
        Self {
            sound: sound.into(),
            at: Some(pos),
            volume: 1.0,
            pitch: 1.0,
            looped: false,
            owner: None,
            distances: None,
            category: SoundCategory::Sfx,
        }
    }
}

/// Downmixes 16-bit PCM (`decoded.channels`) to mono `f32` and linearly
/// resamples from `decoded.sample_rate` to `48_000` Hz.
#[must_use]
pub fn pcm_to_mono_48k(decoded: &DecodedSound) -> Vec<f32> {
    let channels = decoded.channels.max(1) as usize;
    let src_rate = decoded.sample_rate.max(1_000) as u32;
    let frame_count = decoded.samples.len() / channels;
    if frame_count == 0 {
        return Vec::new();
    }

    let inv_ch = 1.0 / (channels as f32 * 32_768.0);
    let mut mono = Vec::with_capacity(frame_count);
    for frame in 0..frame_count {
        let base = frame * channels;
        let mut sum = 0.0f32;
        for ch in 0..channels {
            sum += f32::from(decoded.samples[base + ch]);
        }
        mono.push((sum * inv_ch).clamp(-1.0, 1.0));
    }

    if src_rate == MONOROK_SAMPLE_RATE {
        return mono;
    }

    let ratio = f64::from(src_rate) / f64::from(MONOROK_SAMPLE_RATE);
    let out_len = ((frame_count as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = (i as f64) * ratio;
        let idx = (src_pos.floor() as usize).min(frame_count - 1);
        let next = (idx + 1).min(frame_count - 1);
        let frac = (src_pos - idx as f64) as f32;
        out.push(mono[idx] * (1.0 - frac) + mono[next] * frac);
    }
    out
}

/// Converts a linear gain factor (`0.0..=4.0`) into decibels (`-60.0..=12.0`).
#[must_use]
pub fn linear_to_db(gain: f32) -> f32 {
    if !gain.is_finite() || gain <= 1e-3 {
        -60.0
    } else {
        (20.0 * gain.log10()).clamp(-60.0, 12.0)
    }
}

/// Shared `.ogg` metadata/duration lookup passed to `SoundBoard` (`scripts.rs`).
#[derive(Clone)]
pub struct SoundFiles {
    game_dir: PathBuf,
    cache: Arc<Mutex<SoundCache>>,
}

impl SoundFiles {
    #[must_use]
    pub fn new(game_dir: PathBuf, cache: Arc<Mutex<SoundCache>>) -> Self {
        Self { game_dir, cache }
    }

    #[must_use]
    pub fn seconds(&self, name: &str) -> Option<f64> {
        let mut guard = self.cache.lock().ok()?;
        guard.duration(&self.game_dir, name)
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<DecodedSound>> {
        let mut guard = self.cache.lock().ok()?;
        match guard.load(&self.game_dir, name) {
            Ok(found) => found,
            Err(problem) => {
                log_debug!("Noolith: {problem}");
                None
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct UploadedClip {
    id: AudioClipId,
    params: SoundParams,
    seconds: f64,
    channels: i32,
}

/// Per-level acoustic environment: shared `Surfaces` (for grass, footsteps,
/// wading, bullets, and particle collision regions), `level.som`,
/// `level.snd_env`, `level.snd_static`, and weather `AmbientSounds`.
pub struct LevelSound {
    pub surfaces: Arc<Mutex<Surfaces>>,
    pub footsteps: Footsteps,
    pub last_surface_name: String,
    pub som: Option<SomMesh>,
    pub env_lib: Option<SoundEnvironmentLibrary>,
    pub env_geom: Option<SoundEnvironmentGeometry>,
    pub current_env_name: String,
    pub static_sounds: StaticSounds,
    static_owners: HashMap<usize, (u64, Option<f64>)>,
    pub ambient: AmbientSounds,
    reverb_timer: f32,
    last_reverb_probe: Option<(Vec3, i32)>,
}

impl LevelSound {
    #[must_use]
    pub fn load(
        game_dir: &Path,
        level_name: &str,
        material_library: Option<Arc<GameMaterialLibrary>>,
    ) -> Self {
        Self::load_with_surfaces(game_dir, level_name, material_library, None, None)
    }

    #[must_use]
    pub fn load_with_surfaces(
        game_dir: &Path,
        level_name: &str,
        material_library: Option<Arc<GameMaterialLibrary>>,
        shared_surfaces: Option<Arc<Mutex<Surfaces>>>,
        warm_eye: Option<Vec3>,
    ) -> Self {
        let level_dir = game_dir.join("levels").join(level_name);
        let surfaces = shared_surfaces.unwrap_or_else(|| {
            Arc::new(Mutex::new(Surfaces::with_library(
                &level_dir,
                material_library.map(|arc| (*arc).clone()),
                Vec::new(),
            )))
        });
        if let Some(eye) = warm_eye
            && let Ok(mut surf) = surfaces.lock()
        {
            surf.warm_around(space::unreal_position(eye), 6_400.0);
        }

        let som = std::fs::read(level_dir.join("level.som"))
            .ok()
            .and_then(|bytes| read_som(&bytes).ok())
            .filter(|m| !m.is_empty());

        let env_lib = std::fs::read(game_dir.join("senvironment.xr"))
            .ok()
            .and_then(|bytes| {
                let mut lib = SoundEnvironmentLibrary::default();
                lib.load(&bytes).ok().map(|()| lib)
            });

        let env_geom = env_lib.as_ref().and_then(|lib| {
            let bytes = std::fs::read(level_dir.join("level.snd_env")).ok()?;
            let mut geom = SoundEnvironmentGeometry::default();
            geom.load(&bytes, lib).ok()?;
            (!geom.is_empty()).then_some(geom)
        });

        let static_list = std::fs::read(level_dir.join("level.snd_static"))
            .map(|b| read_static_sounds(&b))
            .unwrap_or_default();

        if let Some(ref s) = som {
            log_debug!("Noolith: level.som, {} polygons", s.len());
        }
        if !static_list.is_empty() {
            log_debug!("Noolith: level.snd_static, {} emitters", static_list.len());
        }

        Self {
            surfaces,
            footsteps: Footsteps::default(),
            last_surface_name: String::new(),
            som,
            env_lib,
            env_geom,
            current_env_name: "open".to_owned(),
            static_sounds: StaticSounds::new(static_list),
            static_owners: HashMap::new(),
            ambient: AmbientSounds::default(),
            reverb_timer: 1.0,
            last_reverb_probe: None,
        }
    }

    #[must_use]
    pub fn describe_env(&self) -> String {
        let surf = if self.last_surface_name.is_empty() {
            "none"
        } else {
            self.last_surface_name.as_str()
        };
        format!(
            "reverb: {}, surface underfoot: {surf}",
            self.current_env_name
        )
    }
}

/// Maximum simultaneous ECS `AudioEmitter` loops kept live in `ctx.world` so
/// level-wide `level.snd_static` and anomaly loops never exhaust or thrash
/// Monorok's 32-voice `SpatialAudioGraph` pool.
const MAX_ACTIVE_LOOP_EMITTERS: usize = 10;

#[derive(Clone, Debug)]
struct ManagedLoop {
    clip: UploadedClip,
    at: Option<Vec3>,
    volume: f32,
    distances: Option<(f32, f32)>,
    category: SoundCategory,
    entity: Option<Entity>,
}

struct DecodedPcmMsg {
    key: (PathBuf, String),
    clip: Option<(Vec<f32>, SoundParams, f64, i32)>,
}

/// Persistent Monorok audio coordinator across launcher menus and levels.
#[derive(Default)]
pub struct SoundSystem {
    cache: Arc<Mutex<SoundCache>>,
    uploaded: HashMap<(PathBuf, String), Option<UploadedClip>>,
    decoding: HashSet<(PathBuf, String)>,
    deferred_plays: Vec<(PathBuf, PlaySound)>,
    worker_tx: Option<mpsc::Sender<(PathBuf, String, String)>>,
    worker_rx: Option<mpsc::Receiver<DecodedPcmMsg>>,
    managed_loops: HashMap<u64, Vec<ManagedLoop>>,
    loops_dirty: bool,
    loop_sync_timer: f32,
    next_owner_id: u64,
}

fn category_volume(category: SoundCategory, shell: &Shell) -> f32 {
    match category {
        SoundCategory::Sfx | SoundCategory::Ui => shell.settings.get("noolith.SoundVolume"),
        SoundCategory::Ambient => {
            shell.settings.get("noolith.SoundVolume") * shell.settings.get("noolith.AmbientVolume")
        }
        SoundCategory::Footstep => {
            shell.settings.get("noolith.SoundVolume") * shell.settings.get("noolith.FootstepVolume")
        }
        SoundCategory::Music => shell.settings.get("noolith.MusicVolume"),
    }
}

impl SoundSystem {
    #[must_use]
    pub fn files_for(&self, game_dir: &Path) -> SoundFiles {
        SoundFiles::new(game_dir.to_path_buf(), Arc::clone(&self.cache))
    }

    pub fn alloc_owner_id(&mut self) -> u64 {
        self.next_owner_id = self.next_owner_id.wrapping_add(1).max(1_000_000);
        self.next_owner_id
    }

    pub fn clear_cache(&mut self) {
        self.decoding.clear();
        self.deferred_plays.clear();
        if let Ok(mut g) = self.cache.lock() {
            *g = SoundCache::default();
        }
    }

    fn ensure_worker(&mut self) {
        if self.worker_tx.is_some() {
            return;
        }
        let cache = Arc::clone(&self.cache);
        let (cmd_tx, cmd_rx) = mpsc::channel::<(PathBuf, String, String)>();
        let (res_tx, res_rx) = mpsc::channel::<DecodedPcmMsg>();
        if std::thread::Builder::new()
            .name("noolith-audio".into())
            .spawn(move || {
                while let Ok((game_dir, norm, raw_name)) = cmd_rx.recv() {
                    let key = (game_dir.clone(), norm);
                    let mut stereo_r: Option<Arc<DecodedSound>> = None;
                    let decoded = cache.lock().ok().and_then(|mut guard| {
                        match guard.load(&game_dir, &raw_name) {
                            Ok(Some(s)) => Some(s),
                            Ok(None) => {
                                let left_name = format!("{raw_name}_l");
                                guard
                                    .load(&game_dir, &left_name)
                                    .ok()
                                    .flatten()
                                    .inspect(|_| {
                                        stereo_r = guard
                                            .load(&game_dir, &format!("{raw_name}_r"))
                                            .ok()
                                            .flatten();
                                    })
                            }
                            Err(problem) => {
                                log_debug!("Noolith: {problem}");
                                None
                            }
                        }
                    });
                    let clip = decoded.and_then(|dec| {
                        let mut pcm = pcm_to_mono_48k(&dec);
                        if let Some(ref right_dec) = stereo_r {
                            let pcm_r = pcm_to_mono_48k(right_dec);
                            for (l, &r) in pcm.iter_mut().zip(pcm_r.iter()) {
                                *l = (*l + r) * 0.5;
                            }
                        }
                        (!pcm.is_empty()).then_some((
                            pcm,
                            dec.params,
                            dec.seconds(),
                            if stereo_r.is_some() { 2 } else { dec.channels },
                        ))
                    });
                    if res_tx.send(DecodedPcmMsg { key, clip }).is_err() {
                        return;
                    }
                }
            })
            .is_ok()
        {
            self.worker_tx = Some(cmd_tx);
            self.worker_rx = Some(res_rx);
        }
    }

    fn drain_decoded(
        &mut self,
        som: Option<&SomMesh>,
        listener: Vec3,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        let mut ready = Vec::new();
        if let Some(ref rx) = self.worker_rx {
            while let Ok(msg) = rx.try_recv() {
                ready.push(msg);
            }
        }
        if ready.is_empty() {
            return;
        }
        for msg in ready {
            self.decoding.remove(&msg.key);
            let uploaded = msg
                .clip
                .map(|(pcm, params, seconds, channels)| UploadedClip {
                    id: ctx.register_audio_pcm_48k(pcm),
                    params,
                    seconds,
                    channels,
                });
            self.uploaded.insert(msg.key, uploaded);
        }
        let pending = std::mem::take(&mut self.deferred_plays);
        for (dir, req) in pending {
            let norm = noolith_game::sound::sound_file(&req.sound);
            let key = (dir.clone(), norm);
            if self.decoding.contains(&key) {
                self.deferred_plays.push((dir, req));
            } else if self.uploaded.get(&key).copied().flatten().is_some() {
                let _ = self.play(&dir, &req, som, listener, shell, ctx);
            }
        }
    }

    pub fn stop_owner(&mut self, owner: u64, ctx: &mut EngineContext) {
        if let Some(loops) = self.managed_loops.remove(&owner) {
            for mut ml in loops {
                if let Some(ent) = ml.entity.take() {
                    ctx.world.despawn(ent);
                }
            }
        }
    }

    pub fn stop_all_loops(&mut self, ctx: &mut EngineContext) {
        self.deferred_plays.clear();
        self.loops_dirty = false;
        for (_, loops) in self.managed_loops.drain() {
            for mut ml in loops {
                if let Some(ent) = ml.entity.take() {
                    ctx.world.despawn(ent);
                }
            }
        }
        ctx.clear_reverb_zones();
    }

    /// Updates position and gain on an existing looping emitter (`owner`).
    #[allow(clippy::too_many_arguments)]
    pub fn retune_owner(
        &mut self,
        owner: u64,
        at: Option<Vec3>,
        volume: f32,
        distances: Option<(f32, f32)>,
        _som: Option<&SomMesh>,
        _listener: Vec3,
        _shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        let Some(loops) = self.managed_loops.get_mut(&owner) else {
            return;
        };
        let tick = ctx.world.tick;
        for ml in loops {
            ml.at = at.filter(|_| ml.clip.channels <= 1);
            ml.volume = volume;
            if distances.is_some() {
                ml.distances = distances;
            }
            if let (Some(ent), Some(pos)) = (ml.entity, ml.at) {
                ctx.world
                    .transforms
                    .insert_tracked(ent, Transform::from_position(pos), tick);
            }
        }
        self.loops_dirty = true;
    }

    fn sync_loop_emitters(
        &mut self,
        som: Option<&SomMesh>,
        listener: Vec3,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        struct Candidate {
            owner: u64,
            idx: usize,
            gain: f32,
            comp_gain: f32,
            falloff: f32,
            occluded: bool,
        }

        let mut candidates = Vec::new();
        for (&owner, list) in &self.managed_loops {
            for (idx, ml) in list.iter().enumerate() {
                let cat_vol = category_volume(ml.category, shell);
                let base_vol = ml.clip.params.base_volume.clamp(0.05, 2.0);
                let (min_d, max_d) = ml
                    .distances
                    .unwrap_or((ml.clip.params.min_dist, ml.clip.params.max_dist));
                let falloff = (1.0 / min_d.clamp(1.0, 25.0)).clamp(0.04, 0.5);
                let (gain, comp_gain, occluded) = match ml.at {
                    Some(pos) => {
                        let dist = (pos - listener).length();
                        let att = attenuation(dist, min_d, max_d);
                        if att <= 1e-4 {
                            continue;
                        }
                        let occ = som.map_or(1.0, |s| {
                            s.ray_transmission(
                                space::xray_position(listener),
                                space::xray_position(pos),
                            )
                        });
                        let g = ml.volume * cat_vol * base_vol * att * occ;
                        // Compensate for `spatialize_emitter_3d`'s `1 / (1 + dist * falloff)` curve.
                        let mono_att = (1.0 / (1.0 + dist * falloff)).clamp(0.02, 1.0);
                        (g, g / mono_att, occ < 0.5)
                    }
                    None => {
                        let g = ml.volume * cat_vol * base_vol;
                        (g, g, false)
                    }
                };
                if gain > 0.003 {
                    candidates.push(Candidate {
                        owner,
                        idx,
                        gain,
                        comp_gain,
                        falloff,
                        occluded,
                    });
                }
            }
        }

        candidates.sort_by(|a, b| b.gain.total_cmp(&a.gain));
        candidates.truncate(MAX_ACTIVE_LOOP_EMITTERS);

        let mut chosen_map: HashMap<(u64, usize), (f32, f32, bool)> =
            HashMap::with_capacity(candidates.len());
        for c in candidates {
            chosen_map.insert((c.owner, c.idx), (c.comp_gain, c.falloff, c.occluded));
        }

        let tick = ctx.world.tick;
        for (&owner, list) in &mut self.managed_loops {
            for (idx, ml) in list.iter_mut().enumerate() {
                let Some(&(comp_gain, falloff, occluded)) = chosen_map.get(&(owner, idx)) else {
                    if let Some(ent) = ml.entity.take() {
                        ctx.world.despawn(ent);
                    }
                    continue;
                };
                let target_db = linear_to_db(comp_gain);
                let pos = ml.at.unwrap_or(listener);
                match ml.entity {
                    Some(ent) => {
                        ctx.world.transforms.insert_tracked(
                            ent,
                            Transform::from_position(pos),
                            tick,
                        );
                        if let Some(em) = ctx.world.audio_emitters.get_mut_tracked(ent, tick) {
                            em.gain_db = target_db;
                            em.occluded = occluded;
                            em.attenuation = falloff;
                        }
                    }
                    None => {
                        let ent = ctx.world.spawn();
                        ctx.world.transforms.insert_tracked(
                            ent,
                            Transform::from_position(pos),
                            tick,
                        );
                        ctx.world.audio_emitters.insert_tracked(
                            ent,
                            AudioEmitter {
                                bus_id: if ml.category == SoundCategory::Ambient {
                                    4
                                } else {
                                    2
                                },
                                gain_db: target_db,
                                occluded,
                                attenuation: falloff,
                            },
                            tick,
                        );
                        ctx.world.insert_custom(ent, AudioClipBinding(ml.clip.id));
                        ml.entity = Some(ent);
                    }
                }
            }
        }
    }

    fn resolve_clip(
        &mut self,
        game_dir: &Path,
        sound_name: &str,
        ctx: &mut EngineContext,
    ) -> Option<UploadedClip> {
        let norm = noolith_game::sound::sound_file(sound_name);
        let key = (game_dir.to_path_buf(), norm);
        if let Some(cached) = self.uploaded.get(&key) {
            return *cached;
        }
        let mut stereo_r: Option<Arc<DecodedSound>> = None;
        let decoded = {
            let mut guard = self.cache.lock().ok()?;
            match guard.load(game_dir, sound_name) {
                Ok(Some(s)) => s,
                Ok(None) => {
                    let left_name = format!("{sound_name}_l");
                    if let Ok(Some(l)) = guard.load(game_dir, &left_name) {
                        stereo_r = guard
                            .load(game_dir, &format!("{sound_name}_r"))
                            .ok()
                            .flatten();
                        l
                    } else {
                        self.uploaded.insert(key, None);
                        return None;
                    }
                }
                Err(problem) => {
                    log_debug!("Noolith: {problem}");
                    self.uploaded.insert(key, None);
                    return None;
                }
            }
        };
        let mut pcm = pcm_to_mono_48k(&decoded);
        if let Some(ref right_dec) = stereo_r {
            let pcm_r = pcm_to_mono_48k(right_dec);
            for (l, &r) in pcm.iter_mut().zip(pcm_r.iter()) {
                *l = (*l + r) * 0.5;
            }
        }
        if pcm.is_empty() {
            self.uploaded.insert(key, None);
            return None;
        }
        let id = ctx.register_audio_pcm_48k(pcm);
        let info = UploadedClip {
            id,
            params: decoded.params,
            seconds: decoded.seconds(),
            channels: if stereo_r.is_some() {
                2
            } else {
                decoded.channels
            },
        };
        self.uploaded.insert(key, Some(info));
        Some(info)
    }

    /// Plays a 2D or 3D sound, or registers a managed looping emitter when
    /// `req.looped` is set. Returns the clip duration in seconds if played.
    pub fn play(
        &mut self,
        game_dir: &Path,
        req: &PlaySound,
        som: Option<&SomMesh>,
        listener: Vec3,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) -> Option<f64> {
        if req.sound.trim().is_empty() {
            return None;
        }
        let cat_vol = category_volume(req.category, shell);
        if cat_vol <= 1e-4 || req.volume <= 1e-4 {
            return None;
        }

        let norm = noolith_game::sound::sound_file(&req.sound);
        let key = (game_dir.to_path_buf(), norm.clone());
        let clip = if let Some(cached) = self.uploaded.get(&key) {
            (*cached)?
        } else if req.category != SoundCategory::Ui && req.category != SoundCategory::Music {
            let est_dur = self.files_for(game_dir).seconds(&req.sound);
            if est_dur.is_none() {
                self.uploaded.insert(key, None);
                return None;
            }
            self.ensure_worker();
            if let Some(ref tx) = self.worker_tx {
                if self.decoding.insert(key.clone()) {
                    let _ = tx.send((game_dir.to_path_buf(), norm, req.sound.clone()));
                }
                if self.deferred_plays.len() < 64 {
                    self.deferred_plays
                        .push((game_dir.to_path_buf(), req.clone()));
                }
                return est_dur;
            }
            self.resolve_clip(game_dir, &req.sound, ctx)?
        } else {
            self.resolve_clip(game_dir, &req.sound, ctx)?
        };
        let base_vol = clip.params.base_volume.clamp(0.05, 2.0);
        // X-Ray plays stereo clips 2D even if a position was requested.
        let spatial_pos = req.at.filter(|_| clip.channels <= 1);

        if req.category == SoundCategory::Music && req.looped {
            ctx.play_music_loop(clip.id, linear_to_db(req.volume * cat_vol * base_vol), 0.35);
            return Some(clip.seconds);
        }

        if req.looped {
            let owner = req.owner.unwrap_or_else(|| self.alloc_owner_id());
            self.managed_loops
                .entry(owner)
                .or_default()
                .push(ManagedLoop {
                    clip,
                    at: spatial_pos,
                    volume: req.volume,
                    distances: req.distances,
                    category: req.category,
                    entity: None,
                });
            if self.managed_loops.len() <= MAX_ACTIVE_LOOP_EMITTERS {
                self.sync_loop_emitters(som, listener, shell, ctx);
            }
            return Some(clip.seconds);
        }

        match spatial_pos {
            Some(pos) => {
                let (min_d, max_d) = req
                    .distances
                    .unwrap_or((clip.params.min_dist, clip.params.max_dist));
                let dist = (pos - listener).length();
                let att = attenuation(dist, min_d, max_d);
                if att <= 1e-4 {
                    return Some(clip.seconds);
                }
                let occ = som.map_or(1.0, |s| {
                    s.ray_transmission(space::xray_position(listener), space::xray_position(pos))
                });
                let gain = req.volume * cat_vol * base_vol * att * occ;
                if gain > 1e-3 {
                    // Compensate for Monorok's built-in inverse-distance attenuation on `play_sfx_3d`
                    // so X-Ray's min/max distance envelope governs audible reach cleanly.
                    let mono_comp = (1.0 + dist * 0.12).min(4.0);
                    ctx.play_sfx_3d(clip.id, pos, Vec3::ZERO, linear_to_db(gain * mono_comp));
                }
            }
            None => {
                let gain = req.volume * cat_vol * base_vol;
                if gain > 1e-3 {
                    ctx.play_sfx_2d(clip.id, linear_to_db(gain));
                }
            }
        }
        Some(clip.seconds)
    }

    /// Plays a main-menu music track on `AudioBus::Music`, returning its
    /// duration in seconds if found.
    pub fn play_menu_music(
        &mut self,
        game_dir: &Path,
        track: &str,
        volume: f32,
        ctx: &mut EngineContext,
    ) -> Option<f64> {
        let clip = self
            .resolve_clip(game_dir, track, ctx)
            .or_else(|| self.resolve_clip(game_dir, &format!("{track}_l"), ctx))?;
        ctx.play_music_loop(
            clip.id,
            linear_to_db(volume * clip.params.base_volume),
            0.25,
        );
        Some(clip.seconds)
    }

    pub fn stop_menu_music(&self, ctx: &mut EngineContext) {
        ctx.stop_music(0.2);
    }

    /// Steps a level's footsteps, physics impact sounds, static sound emitters,
    /// weather ambient channels, and listener reverb zone.
    #[allow(clippy::too_many_arguments)]
    pub fn step_level(
        &mut self,
        dt: f32,
        now_s: f64,
        paused: bool,
        game_dir: &Path,
        listener: Vec3,
        foot_pos: Vec3,
        footstep: Option<Footstep>,
        physics_events: Vec<PhysicsSoundEvent>,
        jolt: &JoltWorld,
        env: Option<&mut LevelEnvironment>,
        level_sound: &mut LevelSound,
        shell: &Shell,
        ctx: &mut EngineContext,
    ) {
        ctx.set_bus_gain_db(AudioBus::Master, 0.0);
        self.drain_decoded(level_sound.som.as_ref(), listener, shell, ctx);

        if paused {
            return;
        }

        self.loop_sync_timer += dt;
        if self.loops_dirty || self.loop_sync_timer >= 0.10 {
            self.loops_dirty = false;
            self.loop_sync_timer = 0.0;
            self.sync_loop_emitters(level_sound.som.as_ref(), listener, shell, ctx);
        }

        // 1. Player footstep on the `gamemtl.xr` surface underfoot.
        if let Some(fs) = footstep {
            let foot_unreal = space::unreal_position(foot_pos);
            let step_res = level_sound.surfaces.lock().ok().map(|mut surf| {
                level_sound
                    .footsteps
                    .step(&mut surf, foot_unreal, fs.step, fs.volume)
            });
            if let Some((step_snd, mtl_name)) = step_res {
                if !mtl_name.is_empty() {
                    level_sound.last_surface_name = mtl_name;
                }
                if let Some(play) = step_snd {
                    let at = space::position(play.at);
                    let _ = self.play(
                        game_dir,
                        &PlaySound {
                            sound: play.sound,
                            at: Some(at),
                            volume: play.volume,
                            pitch: 1.0,
                            looped: false,
                            owner: None,
                            distances: None,
                            category: SoundCategory::Footstep,
                        },
                        level_sound.som.as_ref(),
                        listener,
                        shell,
                        ctx,
                    );
                }
            }
        }

        // 2. Physics collision & breaking sounds.
        for pev in physics_events {
            let _ = self.play(
                game_dir,
                &PlaySound {
                    sound: pev.sound,
                    at: Some(pev.position),
                    volume: pev.volume,
                    pitch: 1.0,
                    looped: false,
                    owner: None,
                    distances: None,
                    category: SoundCategory::Sfx,
                },
                level_sound.som.as_ref(),
                listener,
                shell,
                ctx,
            );
        }

        // 3. Expire finished non-looping `level.snd_static` owners and step `StaticSounds`.
        let expired: Vec<usize> = level_sound
            .static_owners
            .iter()
            .filter_map(|(&idx, &(_, end_t))| end_t.is_some_and(|e| now_s >= e).then_some(idx))
            .collect();
        for idx in expired {
            if let Some((owner, _)) = level_sound.static_owners.remove(&idx) {
                self.stop_owner(owner, ctx);
            }
        }

        let game_ms = env
            .as_ref()
            .map_or(9.0 * 3_600_000.0, |e| e.time() * 1000.0);
        let files_handle = self.files_for(game_dir);
        let static_owners_ref = &level_sound.static_owners;
        let cmds = level_sound.static_sounds.update(
            now_s,
            game_ms,
            |idx| static_owners_ref.contains_key(&idx),
            |_idx, snd_name| files_handle.seconds(snd_name),
        );
        for cmd in cmds {
            match cmd {
                StaticCommand::Stop { index } => {
                    if let Some((owner, _)) = level_sound.static_owners.remove(&index) {
                        self.stop_owner(owner, ctx);
                    }
                }
                StaticCommand::Start { index, looped } => {
                    let Some(spec) = level_sound.static_sounds.sounds().get(index).cloned() else {
                        continue;
                    };
                    let pos = space::from_xray_position(spec.position);
                    let owner = self.alloc_owner_id();
                    let req = PlaySound {
                        sound: spec.sound,
                        at: Some(pos),
                        volume: spec.volume,
                        pitch: spec.pitch,
                        looped,
                        owner: looped.then_some(owner),
                        distances: None,
                        category: SoundCategory::Ambient,
                    };
                    if let Some(dur) = self.play(
                        game_dir,
                        &req,
                        level_sound.som.as_ref(),
                        listener,
                        shell,
                        ctx,
                    ) {
                        if looped {
                            level_sound.static_owners.insert(index, (owner, None));
                        } else {
                            level_sound
                                .static_owners
                                .insert(index, (owner, Some(now_s + dur)));
                        }
                    } else {
                        level_sound.static_sounds.failed(index, now_s);
                    }
                }
            }
        }

        // 4. Weather `CEnvAmbient` random channel one-shots around the listener.
        if let Some(env_ref) = env {
            let amb_name = env_ref.ambient();
            let plays = level_sound
                .ambient
                .update(now_s, &amb_name, |name| env_ref.ambient_channels(name));
            for amb in plays {
                let pos = listener + space::xray_direction([amb.offset[0], 0.0, amb.offset[1]]);
                let _ = self.play(
                    game_dir,
                    &PlaySound {
                        sound: amb.sound,
                        at: Some(pos),
                        volume: 1.0,
                        pitch: 1.0,
                        looped: false,
                        owner: None,
                        distances: None,
                        category: SoundCategory::Ambient,
                    },
                    None,
                    listener,
                    shell,
                    ctx,
                );
            }
        }

        // 5. Listener reverb preset (`level.snd_env` or raycast room geometry).
        level_sound.reverb_timer += dt;
        if level_sound.reverb_timer >= 0.25 {
            level_sound.reverb_timer = 0.0;
            update_listener_reverb(listener, jolt, level_sound, shell, ctx);
        }

        if let Ok(mut surf) = level_sound.surfaces.try_lock() {
            for prob in surf.problems.drain(..) {
                log_warn!("Noolith: {prob}");
            }
        }
    }
}

fn update_listener_reverb(
    listener: Vec3,
    jolt: &JoltWorld,
    level_sound: &mut LevelSound,
    shell: &Shell,
    ctx: &mut EngineContext,
) {
    let strength = reverb::level(shell.settings.get("noolith.Reverb"));
    let strength_q = (strength * 1000.0) as i32;
    if let Some((prev_pos, prev_q)) = level_sound.last_reverb_probe
        && prev_q == strength_q
        && (listener - prev_pos).length_sq() < 0.50 * 0.50
    {
        return;
    }
    level_sound.last_reverb_probe = Some((listener, strength_q));
    ctx.clear_reverb_zones();
    if strength <= 0.0 {
        level_sound.current_env_name = "off".to_owned();
        ctx.add_reverb_zone(ReverbZone3D {
            center: listener,
            half_extents: Vec3::splat(64.0),
            blend_margin_m: 4.0,
            wet_mix: 0.01,
            feedback: 0.15,
            priority: 4,
        });
        return;
    }

    let Some(ref lib) = level_sound.env_lib else {
        ctx.add_reverb_zone(ReverbZone3D {
            center: listener,
            half_extents: Vec3::splat(64.0),
            blend_margin_m: 4.0,
            wet_mix: 0.02,
            feedback: 0.22,
            priority: 4,
        });
        return;
    };

    let preset_idx = level_sound
        .env_geom
        .as_ref()
        .and_then(|geom| geom.query(space::unreal_position(listener)))
        .or_else(|| {
            let filter = SpatialQueryFilter::DEFAULT;
            let ceil_m = CEILING_REACH / 100.0;
            let wall_m = WALL_REACH / 100.0;
            let ceiling_cm = jolt
                .cast_ray_filtered(listener, Vec3::Y, ceil_m, filter)
                .map_or(f32::MAX, |h| h.distance * 100.0);
            let mut walls_cm = [f32::MAX; 8];
            for (i, slot) in walls_cm.iter_mut().enumerate() {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
                if let Some(hit) = jolt.cast_ray_filtered(listener, dir, wall_m, filter) {
                    *slot = hit.distance * 100.0;
                }
            }
            let guessed = guess_environment(ceiling_cm, &walls_cm)?;
            lib.index_of(guessed)
        });

    let Some(env_def) = preset_idx.and_then(|idx| lib.environments().get(idx)) else {
        level_sound.current_env_name = "open".to_owned();
        ctx.add_reverb_zone(ReverbZone3D {
            center: listener,
            half_extents: Vec3::splat(64.0),
            blend_margin_m: 4.0,
            wet_mix: 0.02,
            feedback: 0.22,
            priority: 4,
        });
        return;
    };
    level_sound.current_env_name.clone_from(&env_def.name);
    let rev = to_reverb(env_def);
    let (wet, feedback) = if rev.silent {
        (0.02, 0.22)
    } else {
        (
            (rev.gain * rev.late_gain * strength * 0.32).clamp(0.02, 0.28),
            (1.0 - 0.24 / rev.decay_time.clamp(0.15, 8.0)).clamp(0.25, 0.78),
        )
    };
    ctx.add_reverb_zone(ReverbZone3D {
        center: listener,
        half_extents: Vec3::splat(48.0),
        blend_margin_m: 4.0,
        wet_mix: wet,
        feedback,
        priority: 4,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_to_mono_48k_downmixes_stereo_and_resamples_cleanly() {
        let decoded = DecodedSound {
            channels: 2,
            sample_rate: 24_000,
            samples: vec![16_384, -16_384, 16_384, 16_384, -16_384, -16_384],
            params: SoundParams::default(),
        };
        let mono_48k = pcm_to_mono_48k(&decoded);
        // 3 frames at 24 kHz -> 6 samples at 48 kHz.
        assert_eq!(mono_48k.len(), 6);
        assert!(mono_48k[0].abs() < 1e-4, "L+R cancel at frame 0");
        assert!((mono_48k[2] - 0.5).abs() < 0.05, "both +0.5 at frame 1");
        assert!((mono_48k[4] + 0.5).abs() < 0.05, "both -0.5 at frame 2");
    }

    #[test]
    fn linear_to_db_clamps_silence_and_unity() {
        assert_eq!(linear_to_db(0.0), -60.0);
        assert!((linear_to_db(1.0)).abs() < 1e-5);
        assert!((linear_to_db(0.5) - (-6.0206)).abs() < 0.05);
    }

    #[test]
    fn looping_emitter_spawns_and_despawns_cleanly_in_engine_context() {
        let mut ctx = EngineContext::default();
        let mut sys = SoundSystem::default();
        let clip_id = ctx.register_audio_pcm_48k(vec![0.2; 480]);
        let fake_dir = PathBuf::from("/tmp/noolith_sound_test");
        sys.uploaded.insert(
            (fake_dir.clone(), "sounds/anomaly/buzz.ogg".to_owned()),
            Some(UploadedClip {
                id: clip_id,
                params: SoundParams::default(),
                seconds: 0.01,
                channels: 1,
            }),
        );
        let shell = Shell::new(None, fake_dir.clone());
        let owner = sys.alloc_owner_id();
        let dur = sys.play(
            &fake_dir,
            &PlaySound {
                sound: "anomaly\\buzz".to_owned(),
                at: Some(Vec3::new(2.0, 1.0, -3.0)),
                volume: 0.8,
                pitch: 1.0,
                looped: true,
                owner: Some(owner),
                distances: Some((1.0, 25.0)),
                category: SoundCategory::Ambient,
            },
            None,
            Vec3::ZERO,
            &shell,
            &mut ctx,
        );
        assert!(dur.is_some());
        assert_eq!(ctx.world.audio_emitters.len(), 1);

        sys.stop_owner(owner, &mut ctx);
        assert_eq!(ctx.world.audio_emitters.len(), 0);
    }
}
