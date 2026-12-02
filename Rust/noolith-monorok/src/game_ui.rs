//! X-Ray's in-game UI (`1024x768`), HUD, inventory, PDA, talk/trade/search
//! dialogs, tutorials, `.ogm` Theora videos, saved games, and scripted
//! `MAIN_MNU` rendered onto Monorok's [`SpriteBatcher`]. Port of
//! `SNoolithGameUi` & `UNoolithGameUiSubsystem` (`NoolithGameUi.cpp` on
//! `unreal-last`) and `game_ui/` (on `bevy-last`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use monorok::EngineContext;
use monorok::core::{Vec2, Vec3, Vec4};
use monorok::input::{InputEvent, MouseButton};
use monorok::ui::Sprite;
use noolith_data::game::combat::Difficulty;
use noolith_data::saved_game::{SavedGame, last_saved_game, saved_game_extension};
use noolith_data::text::lower;
use noolith_data::ui::core::{
    BASE_HEIGHT, BASE_WIDTH, DrawQuad, Rect, color_a, color_b, color_g, color_r,
};
use noolith_data::video::TheoraVideo;
use noolith_game::game_ui::{
    DeathMenuTimer, MenuMusic, USE_REACH, UiCommand, UsableTarget, new_game_level, now_timestamp,
    saves_dir_for, usable_in_view,
};
use noolith_game::games::list_levels;
use noolith_script::player::PlayerGame;

use crate::environment::LevelEnvironment;
use crate::game::{GameSession, StartWeapon};
use crate::keys::{self, KeySet, MouseSet};
use crate::people::PeopleState;
use crate::player::LevelPlayer;
use crate::scripts::Scripts;
use crate::shell::Shell;
use crate::sound::{PlaySound, SoundSystem};
use crate::{AppState, LevelChoice, log_debug, log_info, log_warn, space, textures};

/// Snapshot of what the game's scripted UI is showing this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameUiState {
    pub menu_active: bool,
    pub dialog_open: bool,
    pub captures_input: bool,
    pub needs_cursor: bool,
}

/// Restored state of a saved game being loaded into `AppState::Playing`.
#[derive(Clone, Debug)]
pub struct LoadedSave {
    pub feet: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub game_time: u64,
    pub time_of_day: f32,
    pub weather: String,
    pub difficulty: i32,
    pub engine: String,
}

/// High-level transition action requested by `UiCommand` execution in `main.rs`.
#[derive(Clone, Debug)]
pub enum GameUiTransition {
    LoadLevel {
        choice: LevelChoice,
        loaded_save: Option<LoadedSave>,
    },
    ReturnToLauncher,
}

/// Maximum number of `1024x1024` UI sprite/font sheets placed into Monorok's
/// dedicated high-resolution `16,384x16,384` sparse `gUiHiResAtlas` (`256` tiles
/// total), falling back cleanly to `gPbrAtlas` beyond this cap.
const MAX_HIRES_UI_TEXTURES: usize = 250;

/// Maximum aspect ratio (`16:9`) for X-Ray's `*_16.xml` widescreen UI layouts
/// so ultrawide (`21:9`, `32:9`) monitors never horizontally stretch HUD icons,
/// minimaps, menus, or bitmap fonts.
pub const MAX_UI_ASPECT: f32 = 16.0 / 9.0;

/// Computes `(ui_x, ui_w, vh)` in pixels for X-Ray's `1024x768` UI canvas inside
/// `viewport`, clamping horizontal UI scale to `16:9` on ultrawide displays.
#[must_use]
pub fn ui_canvas_metrics(viewport: (u32, u32)) -> (f32, f32, f32) {
    let vw = viewport.0.max(1) as f32;
    let vh = viewport.1.max(1) as f32;
    if vw / vh > MAX_UI_ASPECT + 0.01 {
        let ui_w = vh * MAX_UI_ASPECT;
        let ui_x = (vw - ui_w) * 0.5;
        (ui_x, ui_w, vh)
    } else {
        (0.0, vw, vh)
    }
}

/// Logical `(width, height)` reported to X-Ray's UI context (`widescreen` XML
/// selection and font metrics), capped to `16:9` on ultrawide monitors.
#[must_use]
pub fn ui_logical_viewport(viewport: (u32, u32)) -> (u32, u32) {
    let (_, ui_w, _) = ui_canvas_metrics(viewport);
    (ui_w.round().max(1.0) as u32, viewport.1.max(1))
}

fn register_ui_or_fallback(
    assets: &mut monorok::EngineAssetStore,
    width: u32,
    height: u32,
    rgba8: Vec<u8>,
) -> Option<u32> {
    if assets.ui_texture_count() < MAX_HIRES_UI_TEXTURES {
        Some(assets.register_ui_rgba8_texture(width, height, rgba8))
    } else {
        textures::register_texture_capped(
            assets,
            width,
            height,
            rgba8,
            textures::MAX_ATLAS_TEXTURES,
        )
    }
}

fn update_ui_or_fallback(
    assets: &mut monorok::EngineAssetStore,
    id: u32,
    width: u32,
    height: u32,
    rgba8: Vec<u8>,
) {
    if (id & monorok::EngineAssetStore::UI_TEXTURE_ID_FLAG) != 0 {
        assets.update_ui_rgba8_texture(id, width, height, rgba8);
    } else {
        assets.update_rgba8_texture(id, width, height, rgba8);
    }
}

struct VideoEntry {
    video: TheoraVideo,
    start_secs: f64,
    shown_secs: f64,
}

struct CachedUiTexture {
    id: u32,
    size: [f32; 2],
    video: Option<VideoEntry>,
}

/// Caches `.ntex` UI atlases, `$white`, and `.ogm` `TheoraVideo` frames in
/// `EngineAssetStore`.
#[derive(Default)]
pub struct UiTextureCache {
    game_dir: Option<PathBuf>,
    white_id: Option<u32>,
    entries: HashMap<String, Option<CachedUiTexture>>,
    raw_keys: HashMap<String, String>,
}

impl UiTextureCache {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.raw_keys.clear();
    }

    pub fn set_game_dir(&mut self, dir: Option<&Path>) {
        if self.game_dir.as_deref() == dir {
            return;
        }
        self.game_dir = dir.map(Path::to_path_buf);
        self.entries.clear();
        self.raw_keys.clear();
    }

    /// Pre-registers `$white` and core HUD, font, inventory, PDA, and dialog
    /// `.ntex` atlases during level load so opening UI windows in-game never
    /// triggers a synchronous `topology_generation` atlas rebuild.
    pub fn warm_up(&mut self, dir: &Path, ctx: &mut EngineContext) {
        self.set_game_dir(Some(dir));
        let _ = self.ensure_white(ctx);
        let ui_dir = dir.join("textures").join("ui");
        let Ok(read_dir) = std::fs::read_dir(&ui_dir) else {
            return;
        };
        const PREFIXES: &[&str] = &[
            "ui_common",
            "ui_hud",
            "ui_icon",
            "ui_ingame",
            "ui_font",
            "ui_ani_cursor",
            "ui_cursor",
            "ui_old_textures",
            "ui_grid",
            "ui_inventory",
            "ui_pda",
            "ui_talk",
            "ui_trade",
            "ui_carbody",
            "ui_loot",
            "ui_numpad",
            "ui_actor",
        ];
        let mut names: Vec<(usize, String)> = read_dir
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let ext = path.extension()?.to_str()?;
                if !ext.eq_ignore_ascii_case("ntex") {
                    return None;
                }
                let len = entry.metadata().ok()?.len();
                if len > 64 * 1024 * 1024 {
                    return None;
                }
                let stem = lower(path.file_stem()?.to_str()?);
                let prio = PREFIXES.iter().position(|p| stem.starts_with(p))?;
                Some((prio, format!("ui/{stem}")))
            })
            .collect();
        names.sort();
        let budget = 240usize.saturating_sub(ctx.assets.ui_texture_count());
        let to_warm: Vec<String> = names
            .into_iter()
            .map(|(_, key)| key)
            .filter(|key| !self.entries.contains_key(key))
            .take(budget)
            .collect();
        let decoded_batch = crate::scene::parallel_decode_ui_textures(dir, &to_warm);
        for (key, maybe_decoded) in to_warm.into_iter().zip(decoded_batch) {
            let entry = maybe_decoded.and_then(|(tex, orig)| {
                let id =
                    register_ui_or_fallback(&mut ctx.assets, tex.width, tex.height, tex.rgba8)?;
                Some(CachedUiTexture {
                    id,
                    size: [orig[0] as f32, orig[1] as f32],
                    video: None,
                })
            });
            self.entries.insert(key, entry);
        }
    }

    fn ensure_white(&mut self, ctx: &mut EngineContext) -> (u32, [f32; 2]) {
        let id = *self.white_id.get_or_insert_with(|| {
            ctx.assets
                .register_rgba8_texture(1, 1, vec![255, 255, 255, 255])
        });
        (id, [1.0, 1.0])
    }

    fn resolve(
        &mut self,
        name: &str,
        now_secs: f64,
        tutorial_video: Option<&str>,
        updated_videos: &mut HashSet<String>,
        ctx: &mut EngineContext,
    ) -> Option<(u32, [f32; 2])> {
        if name.is_empty() || name == "$white" {
            return Some(self.ensure_white(ctx));
        }
        if !self.raw_keys.contains_key(name) {
            let norm = lower(&name.replace('\\', "/"));
            let trimmed = norm.trim_start_matches('/').to_owned();
            self.raw_keys.insert(name.to_owned(), trimmed);
        }
        let key = self.raw_keys.get(name)?;
        if key.is_empty() {
            return Some(self.ensure_white(ctx));
        }
        if !self.entries.contains_key(key.as_str()) {
            let loaded = self
                .game_dir
                .as_deref()
                .and_then(|dir| load_ui_texture(dir, key, now_secs, ctx));
            self.entries.insert(key.clone(), loaded);
        }
        let entry = self.entries.get_mut(key.as_str())?.as_mut()?;
        if let Some(ref mut vid) = entry.video
            && !updated_videos.contains(key.as_str())
        {
            updated_videos.insert(key.clone());
            if now_secs - vid.shown_secs > 0.5 {
                vid.start_secs += now_secs - vid.shown_secs;
            }
            vid.shown_secs = now_secs;
            let is_tutorial = tutorial_video
                .is_some_and(|tv| lower(&tv.replace('\\', "/")).trim_start_matches('/') == key);
            let time_ms = ((now_secs - vid.start_secs).max(0.0) * 1000.0) as u32;
            if vid.video.update(time_ms, !is_tutorial) {
                let w = vid.video.surface_width().max(1) as u32;
                let h = vid.video.surface_height().max(1) as u32;
                update_ui_or_fallback(
                    &mut ctx.assets,
                    entry.id,
                    w,
                    h,
                    bgra_to_rgba(vid.video.bgra()),
                );
            }
        }
        Some((entry.id, entry.size))
    }
}

fn bgra_to_rgba(bgra: &[u8]) -> Vec<u8> {
    bgra.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect()
}

fn load_ui_texture(
    game_dir: &Path,
    texture: &str,
    now_secs: f64,
    ctx: &mut EngineContext,
) -> Option<CachedUiTexture> {
    let key = lower(&texture.replace('\\', "/"));
    let key = key.trim_start_matches('/');
    if key.is_empty() {
        return None;
    }
    let base = game_dir.join("textures").join(key);
    let ogm = base.with_extension("ogm");
    if TheoraVideo::supported()
        && let Ok(bytes) = std::fs::read(&ogm)
    {
        let mut video = TheoraVideo::new();
        if video.open(&bytes).is_ok() {
            let alpha_path = game_dir.join("textures").join(format!("{key}#alpha.ogm"));
            if let Ok(alpha) = std::fs::read(alpha_path) {
                video.open_alpha(&alpha);
            }
            let w = video.surface_width().max(1) as u32;
            let h = video.surface_height().max(1) as u32;
            let id = register_ui_or_fallback(&mut ctx.assets, w, h, bgra_to_rgba(video.bgra()))?;
            return Some(CachedUiTexture {
                id,
                size: [w as f32, h as f32],
                video: Some(VideoEntry {
                    video,
                    start_secs: now_secs,
                    shown_secs: now_secs,
                }),
            });
        }
    }

    let ntex_path = base.with_extension("ntex");
    let (decoded, orig) =
        textures::decode_ntex_file_with_orig_size(&ntex_path, textures::MAX_UI_TEXTURE_SIDE)?;
    let id = register_ui_or_fallback(
        &mut ctx.assets,
        decoded.width,
        decoded.height,
        decoded.rgba8,
    )?;
    Some(CachedUiTexture {
        id,
        size: [orig[0] as f32, orig[1] as f32],
        video: None,
    })
}

/// Clips `quad` in `1024x768` UI space against `quad.scissor` (when
/// `quad.clipped` is set), interpolates its UVs, and converts into a Monorok
/// [`Sprite`] scaled to `viewport` (preserving `16:9` proportions on ultrawide
/// displays).
#[must_use]
pub fn quad_to_sprite(
    quad: &DrawQuad,
    texture_id: u32,
    tex_size: [f32; 2],
    viewport: (u32, u32),
    layer: i16,
    z_order: i16,
) -> Option<Sprite> {
    quad_to_sprite_aligned(quad, texture_id, tex_size, viewport, true, layer, z_order)
}

#[must_use]
pub fn quad_to_sprite_aligned(
    quad: &DrawQuad,
    texture_id: u32,
    tex_size: [f32; 2],
    viewport: (u32, u32),
    centered_panel: bool,
    layer: i16,
    z_order: i16,
) -> Option<Sprite> {
    let tex_w = tex_size[0].max(1.0);
    let tex_h = tex_size[1].max(1.0);
    let (mut u1, mut u2) = if quad.texels.x1 < 0.0 || quad.texels.x2 < 0.0 {
        if quad.texels.x1 < quad.texels.x2 {
            (1.0, 0.0)
        } else {
            (0.0, 1.0)
        }
    } else {
        (quad.texels.x1 / tex_w, quad.texels.x2 / tex_w)
    };
    let (mut v1, mut v2) = if quad.texels.y1 < 0.0 || quad.texels.y2 < 0.0 {
        if quad.texels.y1 < quad.texels.y2 {
            (1.0, 0.0)
        } else {
            (0.0, 1.0)
        }
    } else {
        (quad.texels.y1 / tex_h, quad.texels.y2 / tex_h)
    };

    let turn_mod = quad.turn.rem_euclid(4) as u8;
    let rotated = quad.angle.abs() > 1e-4;

    let mut sx1 = quad.screen.x1;
    let mut sy1 = quad.screen.y1;
    let mut sx2 = quad.screen.x2;
    let mut sy2 = quad.screen.y2;
    let w = sx2 - sx1;
    let h = sy2 - sy1;
    if w <= 1e-3 || h <= 1e-3 {
        return None;
    }

    if quad.clipped {
        let sc: Rect = quad.scissor;
        if sc.x2 <= sc.x1 || sc.y2 <= sc.y1 {
            return None;
        }
        if rotated {
            let cx = (sx1 + sx2) * 0.5;
            let cy = (sy1 + sy2) * 0.5;
            if cx < sc.x1 || cx > sc.x2 || cy < sc.y1 || cy > sc.y2 {
                return None;
            }
        } else if quad.circular_clip {
            // Keep `sx1..sx2, sy1..sy2` equal to the exact circular radar aperture `sc`
            // so `ui_msdf_composite.slang` evaluates a true 360-degree 1-px anti-aliased
            // circle even when standing near or beyond `bound_rect`!
            let tx1 = (sc.x1 - sx1) / w;
            let tx2 = (sc.x2 - sx1) / w;
            let ty1 = (sc.y1 - sy1) / h;
            let ty2 = (sc.y2 - sy1) / h;
            let ((su1, su2), (sv1, sv2)) = match turn_mod {
                1 => ((ty1, ty2), (1.0 - tx2, 1.0 - tx1)),
                2 => ((1.0 - tx2, 1.0 - tx1), (1.0 - ty2, 1.0 - ty1)),
                3 => ((1.0 - ty2, 1.0 - ty1), (tx1, tx2)),
                _ => ((tx1, tx2), (ty1, ty2)),
            };
            let du = u2 - u1;
            let dv = v2 - v1;
            u2 = u1 + du * su2;
            u1 += du * su1;
            v2 = v1 + dv * sv2;
            v1 += dv * sv1;
            sx1 = sc.x1;
            sy1 = sc.y1;
            sx2 = sc.x2;
            sy2 = sc.y2;
        } else {
            let cx1 = sx1.max(sc.x1);
            let cy1 = sy1.max(sc.y1);
            let cx2 = sx2.min(sc.x2);
            let cy2 = sy2.min(sc.y2);
            if cx2 <= cx1 || cy2 <= cy1 {
                return None;
            }
            let tx1 = (cx1 - sx1) / w;
            let tx2 = (cx2 - sx1) / w;
            let ty1 = (cy1 - sy1) / h;
            let ty2 = (cy2 - sy1) / h;
            let ((su1, su2), (sv1, sv2)) = match turn_mod {
                1 => ((ty1, ty2), (1.0 - tx2, 1.0 - tx1)),
                2 => ((1.0 - tx2, 1.0 - tx1), (1.0 - ty2, 1.0 - ty1)),
                3 => ((1.0 - ty2, 1.0 - ty1), (tx1, tx2)),
                _ => ((tx1, tx2), (ty1, ty2)),
            };
            let du = u2 - u1;
            let dv = v2 - v1;
            u2 = u1 + du * su2;
            u1 += du * su1;
            v2 = v1 + dv * sv2;
            v1 += dv * sv1;
            sx1 = cx1;
            sy1 = cy1;
            sx2 = cx2;
            sy2 = cy2;
        }
    }

    let vw = viewport.0.max(1) as f32;
    let (ui_x, ui_w, vh) = ui_canvas_metrics(viewport);
    let scale_x = ui_w / BASE_WIDTH;
    let scale_y = vh / BASE_HEIGHT;
    let anchor_x = if ui_x <= 0.5 || centered_panel {
        ui_x
    } else {
        let ref_cx = if quad.clipped {
            (quad.scissor.x1 + quad.scissor.x2) * 0.5
        } else {
            (quad.screen.x1 + quad.screen.x2) * 0.5
        };
        if ref_cx < 340.0 {
            0.0
        } else if ref_cx > 684.0 {
            vw - ui_w
        } else {
            ui_x
        }
    };

    let tint = Vec4::new(
        f32::from(color_r(quad.color) as u8) / 255.0,
        f32::from(color_g(quad.color) as u8) / 255.0,
        f32::from(color_b(quad.color) as u8) / 255.0,
        f32::from(color_a(quad.color) as u8) / 255.0,
    );
    if tint.w <= 1e-4 {
        return None;
    }

    Some(Sprite {
        position: Vec2::new(anchor_x + sx1 * scale_x, sy1 * scale_y),
        size: Vec2::new((sx2 - sx1) * scale_x, (sy2 - sy1) * scale_y),
        uv_min: Vec2::new(u1, v1),
        uv_max: Vec2::new(u2, v2),
        tint,
        layer,
        z_order: i32::from(z_order),
        atlas_texture_id: texture_id,
        rotation_rad: quad.angle,
        uv_turn: turn_mod,
        additive: quad.additive,
        circular_clip: quad.circular_clip,
    })
}

#[must_use]
pub fn sanitize_save_name(raw: &str, ext: &str) -> Option<String> {
    let trimmed = raw.trim();
    let stripped = if trimmed.len() > ext.len()
        && trimmed.is_char_boundary(trimmed.len() - ext.len())
        && trimmed[trimmed.len() - ext.len()..].eq_ignore_ascii_case(ext)
    {
        trimmed[..trimmed.len() - ext.len()].trim()
    } else {
        trimmed
    };
    if stripped.is_empty()
        || stripped == "."
        || stripped == ".."
        || stripped.contains('/')
        || stripped.contains('\\')
    {
        return None;
    }
    let cleaned: String = stripped
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        None
    } else {
        Some(cleaned.to_owned())
    }
}

fn difficulty_from_id(id: i32) -> Difficulty {
    match id.clamp(0, 3) {
        0 => Difficulty::Novice,
        1 => Difficulty::Stalker,
        2 => Difficulty::Veteran,
        _ => Difficulty::Master,
    }
}

fn current_context_info(
    scripts: Option<&Scripts>,
    active_choice: Option<&LevelChoice>,
    shell: &Shell,
) -> Option<(String, PathBuf, PathBuf)> {
    if let Some(sc) = scripts {
        return Some((
            sc.game().to_owned(),
            sc.game_dir().to_path_buf(),
            sc.saves_dir().to_path_buf(),
        ));
    }
    let ch = active_choice?;
    let saves = saves_dir_for(shell.settings_path(), &ch.game_dir, &ch.game);
    Some((ch.game.clone(), ch.game_dir.clone(), saves))
}

/// Persistent coordinator for X-Ray's scripted UI, main-menu music, death menu
/// timer, and saved games.
#[derive(Default)]
pub struct GameUiManager {
    pub state: GameUiState,
    pub paused: bool,
    pub textures: UiTextureCache,
    pub queued_commands: Vec<UiCommand>,
    held_keys: BTreeSet<i32>,
    prev_mouse: MouseSet,
    prev_keys: KeySet,
    updated_videos: HashSet<String>,
    music: MenuMusic,
    music_end_secs: Option<f64>,
    death: DeathMenuTimer,
    looked_at_cache: Option<(f64, u16)>,
}

impl GameUiManager {
    pub fn reset_on_state_exit(&mut self, sound_sys: &SoundSystem, ctx: &mut EngineContext) {
        if self.music_end_secs.take().is_some() {
            sound_sys.stop_menu_music(ctx);
        }
        self.music.reset();
        self.held_keys.clear();
        self.prev_mouse.clear();
        self.prev_keys.clear();
        self.death.reset();
        self.looked_at_cache = None;
        self.state = GameUiState::default();
        self.paused = false;
    }

    /// Formats a grouped summary of active UI quads (`noolith.UiQuads`).
    #[must_use]
    pub fn describe_quads(scripts: Option<&Scripts>) -> Vec<String> {
        let Some(sc) = scripts else {
            return vec!["UI quads: 0 (no active UI context)".to_owned()];
        };
        let core = sc.engine.core();
        if !core.has_ui_context() {
            return vec!["UI quads: 0 (no active UI context)".to_owned()];
        }
        let ui_ctx = core.ui_context();
        let quads = &ui_ctx.borrow().draw.quads;
        let mut by_tex: BTreeMap<String, usize> = BTreeMap::new();
        for q in quads {
            let tex = if q.texture.is_empty() {
                "$white".to_owned()
            } else {
                q.texture.clone()
            };
            *by_tex.entry(tex).or_default() += 1;
        }
        let mut out = vec![format!(
            "UI quads: {} across {} textures",
            quads.len(),
            by_tex.len()
        )];
        for (tex, count) in by_tex {
            out.push(format!("  {count:>5}  {tex}"));
        }
        out
    }

    #[must_use]
    pub fn target_looked_at(
        player: &LevelPlayer,
        people: Option<&PeopleState>,
        scripts: &Scripts,
    ) -> u16 {
        if player.rules.waiting || scripts.engine.alife().is_none() {
            return 0xFFFF;
        }
        let eye = space::xray_position(player.eye());
        let view = player.rules.view();
        let creatures = people
            .map(PeopleState::usable_targets)
            .unwrap_or_default()
            .into_iter();
        let props = scripts
            .engine
            .usable_level_objects()
            .into_iter()
            .map(|(id, position)| UsableTarget {
                id,
                position,
                creature: false,
            });
        usable_in_view(eye, view, USE_REACH, creatures.chain(props))
    }

    /// Lets `kUSE` talk to a stalker, search a corpse/stash, or use a scripted
    /// object before `LevelItems` consumes it for floor pickup.
    pub fn try_use_target(
        player_game: &PlayerGame,
        scripts: Option<&Scripts>,
        people: Option<&PeopleState>,
        player: &LevelPlayer,
    ) {
        let Some(sc) = scripts else {
            return;
        };
        if !player_game.peek_use_request() || player_game.actor_status().dead {
            return;
        }
        let looked_at = Self::target_looked_at(player, people, sc);
        if looked_at == 0xFFFF {
            return;
        }
        let core = sc.engine.core();
        if core.start_talk(looked_at) || core.start_search(looked_at) || core.use_object(looked_at)
        {
            player_game.take_use_request();
        }
    }

    /// Pre-loads core HUD, inventory, PDA, dialog, and font `.ntex` atlases
    /// during level load so opening UI screens in-game never stalls rendering.
    pub fn warm_up(&mut self, game_dir: &Path, ctx: &mut EngineContext) {
        self.textures.warm_up(game_dir, ctx);
    }

    /// Feeds input, steps `core.ui_frame`, updates menu music & UI sounds, and
    /// emits `1024x768` quads into `ctx.sprite_batcher`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn step_and_draw(
        &mut self,
        dt: f32,
        now_secs: f64,
        app_state: AppState,
        game_menu_open: bool,
        console_open: bool,
        unattended: bool,
        events: &[InputEvent],
        viewport: (u32, u32),
        shell: &Shell,
        player_game: Option<&Rc<PlayerGame>>,
        scripts: Option<&Scripts>,
        player: Option<&LevelPlayer>,
        people: Option<&PeopleState>,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) {
        let in_playing = app_state == AppState::Playing;
        let Some(sc) = scripts else {
            self.paused = in_playing && game_menu_open;
            if self.music_end_secs.take().is_some() {
                sound_sys.stop_menu_music(ctx);
            }
            self.held_keys.clear();
            self.state = GameUiState::default();
            return;
        };

        let core = sc.engine.core();
        self.textures.set_game_dir(Some(sc.game_dir()));

        if let Some(pg) = player_game
            && core.is_game_ui_active() != in_playing
        {
            pg.set_game_ui_active(core, in_playing);
        }

        let mut menu_active = core.is_main_menu_active();
        if in_playing && let Some(pg) = player_game {
            let status = pg.actor_status();
            if self.death.update(status.dead, menu_active, dt) {
                pg.release_weapon(Some(core));
                core.execute_console("main_menu on");
                menu_active = core.is_main_menu_active();
            }
            if !menu_active
                && !status.dead
                && let Some(lp) = player
            {
                let looked = match self.looked_at_cache {
                    Some((last_s, cached))
                        if !pg.peek_use_request() && now_secs - last_s < 0.065 =>
                    {
                        cached
                    }
                    _ => {
                        let fresh = Self::target_looked_at(lp, people, sc);
                        self.looked_at_cache = Some((now_secs, fresh));
                        fresh
                    }
                };
                pg.show_use_tip(core, looked);
            }
        }

        if !in_playing && !menu_active {
            if self.music_end_secs.take().is_some() {
                sound_sys.stop_menu_music(ctx);
            }
            self.music.reset();
            self.held_keys.clear();
            self.state = GameUiState::default();
            return;
        }

        let dialog_open = in_playing && !menu_active && PlayerGame::is_game_dialog_open(core);
        let captures_input = menu_active || dialog_open;

        let cur_mouse = MouseSet::poll(ctx);
        let cur_keys = KeySet::poll(ctx);

        if !game_menu_open && !console_open && !unattended {
            let (cx, cy) = ctx.cursor_position_px();
            let (ui_x, ui_w, vh) = ui_canvas_metrics(viewport);
            let ux = ((cx - ui_x) * BASE_WIDTH / ui_w).clamp(0.0, BASE_WIDTH);
            let uy = (cy * BASE_HEIGHT / vh).clamp(0.0, BASE_HEIGHT);
            core.ui_mouse_move(ux, uy);

            if captures_input {
                for (btn, code) in [
                    (MouseButton::Left, 0),
                    (MouseButton::Right, 1),
                    (MouseButton::Middle, 2),
                ] {
                    if cur_mouse.contains(btn) && !self.prev_mouse.contains(btn) {
                        core.ui_mouse_move(ux, uy);
                        core.ui_mouse_button(code, true);
                    }
                    if !cur_mouse.contains(btn) && self.prev_mouse.contains(btn) {
                        core.ui_mouse_move(ux, uy);
                        core.ui_mouse_button(code, false);
                    }
                }
                for btn in [MouseButton::Back, MouseButton::Forward] {
                    let dik = keys::dik_of_button(btn);
                    if cur_mouse.contains(btn) && !self.prev_mouse.contains(btn) && dik != 0 {
                        core.ui_key(dik, true);
                    }
                    if !cur_mouse.contains(btn) && self.prev_mouse.contains(btn) && dik != 0 {
                        core.ui_key(dik, false);
                    }
                }
                let wheel = ctx.scroll_delta();
                if wheel.abs() > 1e-3 {
                    core.ui_mouse_wheel(wheel);
                }
                for k in cur_keys.difference(self.prev_keys) {
                    let dik = keys::dik_of_key(k);
                    if dik != 0 {
                        self.held_keys.insert(dik);
                        core.ui_key(dik, true);
                    }
                }
                for k in self.prev_keys.difference(cur_keys) {
                    let dik = keys::dik_of_key(k);
                    if dik != 0 {
                        self.held_keys.remove(&dik);
                        core.ui_key(dik, false);
                    }
                }
                for ev in events {
                    match *ev {
                        InputEvent::KeyPressed(k)
                            if !cur_keys.contains(k) && !self.prev_keys.contains(k) =>
                        {
                            let dik = keys::dik_of_key(k);
                            if dik != 0 {
                                core.ui_key(dik, true);
                                core.ui_key(dik, false);
                            }
                        }
                        InputEvent::TextInput(ch) if !ch.is_control() => {
                            let mut buf = [0u8; 4];
                            core.ui_text_input(ch.encode_utf8(&mut buf));
                        }
                        _ => {}
                    }
                }
                for &dik in &self.held_keys {
                    core.ui_key_hold(dik);
                }
            } else {
                self.held_keys.clear();
                if core.has_active_tutorial() {
                    for k in cur_keys.difference(self.prev_keys) {
                        let dik = keys::dik_of_key(k);
                        if dik != 0 {
                            core.tutorial_key(dik);
                        }
                    }
                    for ev in events {
                        if let InputEvent::KeyPressed(k) = *ev
                            && !cur_keys.contains(k)
                            && !self.prev_keys.contains(k)
                        {
                            let dik = keys::dik_of_key(k);
                            if dik != 0 {
                                core.tutorial_key(dik);
                            }
                        }
                    }
                }
            }
        } else {
            self.held_keys.clear();
        }
        self.prev_mouse = cur_mouse;
        self.prev_keys = cur_keys;

        let time_ms = (now_secs * 1000.0) as u32;
        core.ui_frame(time_ms);

        let menu_active = core.is_main_menu_active();
        let dialog_open = in_playing && !menu_active && PlayerGame::is_game_dialog_open(core);
        let captures_input = menu_active || dialog_open;
        let needs_cursor = core.ui_needs_cursor();

        sc.set_paused_by_menu(in_playing && menu_active);
        self.paused = in_playing && (menu_active || sc.is_script_paused() || game_menu_open);

        if menu_active {
            self.update_menu_music(sc, shell, now_secs, sound_sys, ctx);
        } else if self.music_end_secs.take().is_some() {
            sound_sys.stop_menu_music(ctx);
            self.music.reset();
        }

        let listener = ctx.environment.camera_eye;
        for snd in sc.take_ui_sounds() {
            let mut req = PlaySound::sfx_2d(snd, 1.0);
            req.category = crate::sound::SoundCategory::Ui;
            let _ = sound_sys.play(sc.game_dir(), &req, None, listener, shell, ctx);
        }

        let tutorial_video = core
            .tutorial_progress()
            .map(|(_, video)| video)
            .filter(|v| !v.is_empty());
        if core.has_ui_context() {
            let ui_ctx = core.ui_context();
            let ui_borrow = ui_ctx.borrow();
            let centered_panel = captures_input || tutorial_video.is_some();
            self.emit_quads(
                &ui_borrow.draw.quads,
                now_secs,
                tutorial_video.as_deref(),
                viewport,
                centered_panel,
                menu_active,
                ctx,
            );
        }

        self.state = GameUiState {
            menu_active,
            dialog_open,
            captures_input,
            needs_cursor,
        };
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_quads(
        &mut self,
        quads: &[DrawQuad],
        now_secs: f64,
        tutorial_video: Option<&str>,
        viewport: (u32, u32),
        centered_panel: bool,
        menu_active: bool,
        ctx: &mut EngineContext,
    ) {
        self.updated_videos.clear();
        let (ui_x, ui_w, vh) = ui_canvas_metrics(viewport);
        if menu_active && ui_x > 1.0 {
            for (bx, bw, z) in [(0.0, ui_x + 1.0, 0i32), (ui_x + ui_w - 1.0, ui_x + 1.0, 1)] {
                ctx.sprite_batcher.push(Sprite {
                    position: Vec2::new(bx, 0.0),
                    size: Vec2::new(bw, vh),
                    uv_min: Vec2::ZERO,
                    uv_max: Vec2::ONE,
                    tint: Vec4::new(0.0, 0.0, 0.0, 1.0),
                    layer: 98,
                    z_order: z,
                    atlas_texture_id: u32::MAX,
                    ..Sprite::default()
                });
            }
        }
        // `SpriteBatcher` sorts by `(layer, atlas_texture_id, z_order)`. Coalesce
        // consecutive quads sharing the same `(atlas_texture_id, additive, circular_clip)`
        // into one `layer` (ordered by `z_order = idx`) so multi-glyph text blocks and
        // icon grids batch together while preserving exact painter's order across texture
        // transitions!
        let mut cur_layer: i16 = 99;
        let mut last_batch_key: Option<(u32, bool, bool)> = None;
        for (idx, quad) in quads.iter().enumerate() {
            let Some((tex_id, tex_size)) = self.textures.resolve(
                &quad.texture,
                now_secs,
                tutorial_video,
                &mut self.updated_videos,
                ctx,
            ) else {
                continue;
            };
            let batch_key = (tex_id, quad.additive, quad.circular_clip);
            if last_batch_key != Some(batch_key) {
                cur_layer = cur_layer.saturating_add(1).min(30_100);
                last_batch_key = Some(batch_key);
            }
            let z = (idx.min(i16::MAX as usize)) as i16;
            if let Some(sp) = quad_to_sprite_aligned(
                quad,
                tex_id,
                tex_size,
                viewport,
                centered_panel,
                cur_layer,
                z,
            ) {
                ctx.sprite_batcher.push(sp);
            }
        }
    }

    fn update_menu_music(
        &mut self,
        scripts: &Scripts,
        shell: &Shell,
        now_secs: f64,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) {
        if let Some(end_at) = self.music_end_secs {
            if now_secs < end_at {
                return;
            }
            self.music_end_secs = None;
        }
        if self.music.is_exhausted() {
            return;
        }
        let (tracks, random) = scripts.engine.menu_music();
        if tracks.is_empty() {
            return;
        }
        let vol = shell.settings.get("noolith.MusicVolume");
        if vol <= 0.0 {
            return;
        }
        for _ in 0..tracks.len() {
            let Some(track) = self.music.next_track(&tracks, random) else {
                return;
            };
            if let Some(dur) = sound_sys.play_menu_music(scripts.game_dir(), track, vol, ctx) {
                self.music_end_secs = Some(now_secs + dur.max(1.0));
                return;
            }
        }
        self.music.mark_missing();
    }

    /// Drains and executes pending `UiCommand`s (`start`, `save`, `load`,
    /// `load_last_save`, `quit`), returning an optional state transition.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn run_pending_commands(
        &mut self,
        app_state: AppState,
        active_choice: Option<&LevelChoice>,
        shell: &Shell,
        start_weapon: StartWeapon,
        game_session: &mut Option<GameSession>,
        scripts: &mut Option<Scripts>,
        player: Option<&LevelPlayer>,
        env: Option<&LevelEnvironment>,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) -> Option<GameUiTransition> {
        let mut pending = Vec::new();
        if let Some(sc) = scripts.as_ref() {
            pending.extend(sc.take_commands());
        }
        pending.append(&mut self.queued_commands);
        if pending.is_empty() {
            return None;
        }

        let mut transition = None;
        for cmd in pending {
            match cmd {
                UiCommand::Ignored => {}
                UiCommand::NewGame => {
                    let Some((game, game_dir, _)) =
                        current_context_info(scripts.as_ref(), active_choice, shell)
                    else {
                        continue;
                    };
                    let mut lvl = new_game_level(&game).to_owned();
                    if !game_dir.join("levels").join(&lvl).exists()
                        && let Some((_, first)) = list_levels(&shell.data_root)
                            .into_iter()
                            .find(|(g, _)| *g == game)
                    {
                        lvl = first;
                    }
                    let diff = scripts.as_ref().map(|s| s.engine.game_difficulty());
                    if let Some(sc) = scripts.take() {
                        sc.shutdown(sound_sys, ctx);
                    }
                    if self.music_end_secs.take().is_some() {
                        sound_sys.stop_menu_music(ctx);
                    }
                    let sess = match game_session.take() {
                        Some(s) if s.matches_dir(&game_dir) => s,
                        _ => GameSession::open(&game_dir, start_weapon),
                    };
                    if let Some(d) = diff {
                        sess.player.set_difficulty(difficulty_from_id(d));
                    }
                    sess.player.new_game_actor(None);
                    *game_session = Some(sess);
                    self.death.reset();
                    log_info!("Noolith: starting a new game on {game} / {lvl}");
                    transition = Some(GameUiTransition::LoadLevel {
                        choice: LevelChoice {
                            game,
                            game_dir,
                            level: lvl,
                        },
                        loaded_save: None,
                    });
                }
                UiCommand::SaveGame(raw_name) => {
                    if app_state != AppState::Playing {
                        continue;
                    }
                    let (Some((game, _, saves_dir)), Some(ch), Some(lp)) = (
                        current_context_info(scripts.as_ref(), active_choice, shell),
                        active_choice,
                        player,
                    ) else {
                        continue;
                    };
                    let ext = saved_game_extension(&game);
                    let Some(name) = sanitize_save_name(&raw_name, ext) else {
                        continue;
                    };
                    let unreal_pos = space::unreal_position(lp.feet());
                    let (tod, weather) = match env {
                        Some(e) => (f64::from(e.time()), e.weather_name().to_owned()),
                        None => (9.0 * 3600.0, String::new()),
                    };
                    let (game_time, difficulty, engine_json) = match scripts.as_ref() {
                        Some(sc) => (
                            sc.engine.host().game_time(),
                            sc.engine.game_difficulty(),
                            sc.engine.save_engine_json(),
                        ),
                        None => (
                            noolith_script::game_time::generate_time(2012, 6, 1, 0, 0, 0, 0)
                                + (tod * 1000.0) as u64,
                            1,
                            String::new(),
                        ),
                    };
                    let (actor_json, actor_hp, world_json) = match game_session.as_ref() {
                        Some(gs) => (
                            gs.player.actor_json(),
                            f64::from(gs.player.actor_status().health),
                            gs.player.world_json(),
                        ),
                        None => (String::new(), 1.0, String::new()),
                    };
                    let saved = SavedGame {
                        version: if engine_json.is_empty() { 1 } else { 2 },
                        game: ch.game.clone(),
                        level: ch.level.clone(),
                        position: [
                            f64::from(unreal_pos[0]),
                            f64::from(unreal_pos[1]),
                            f64::from(unreal_pos[2]),
                        ],
                        yaw: f64::from(lp.rules.yaw.to_degrees()),
                        pitch: f64::from(lp.rules.pitch.to_degrees()),
                        game_time,
                        time_of_day: tod,
                        weather,
                        difficulty,
                        actor_health: actor_hp,
                        real_time: now_timestamp(),
                        actor: actor_json,
                        world: world_json,
                        engine: engine_json,
                    };
                    if let Err(err) = std::fs::create_dir_all(&saves_dir) {
                        log_warn!("Noolith: can't create {}: {err}", saves_dir.display());
                        continue;
                    }
                    let path = saves_dir.join(format!("{name}{ext}"));
                    if saved.write(&path) {
                        log_info!("Noolith: saved {name} ({})", ch.level);
                    } else {
                        shell.report(&format!("Noolith: couldn't write save {name}."), true);
                    }
                }
                UiCommand::LoadGame(raw_name) => {
                    let Some((game, game_dir, saves_dir)) =
                        current_context_info(scripts.as_ref(), active_choice, shell)
                    else {
                        continue;
                    };
                    if let Some(tr) = self.load_save_by_name(
                        &game,
                        &game_dir,
                        &saves_dir,
                        &raw_name,
                        shell,
                        start_weapon,
                        game_session,
                        scripts,
                        sound_sys,
                        ctx,
                    ) {
                        transition = Some(tr);
                    }
                }
                UiCommand::LoadLastSave => {
                    let Some((game, game_dir, saves_dir)) =
                        current_context_info(scripts.as_ref(), active_choice, shell)
                    else {
                        continue;
                    };
                    let ext = saved_game_extension(&game);
                    let latest = last_saved_game(&saves_dir, ext);
                    if latest.is_empty() {
                        shell.report("Noolith: no saved game to load.", true);
                    } else if let Some(tr) = self.load_save_by_name(
                        &game,
                        &game_dir,
                        &saves_dir,
                        &latest,
                        shell,
                        start_weapon,
                        game_session,
                        scripts,
                        sound_sys,
                        ctx,
                    ) {
                        transition = Some(tr);
                    }
                }
                UiCommand::QuitToLauncher => {
                    if self.music_end_secs.take().is_some() {
                        sound_sys.stop_menu_music(ctx);
                    }
                    if app_state == AppState::Playing {
                        if let Some(sc) = scripts.as_ref() {
                            sc.engine.activate_main_menu(false);
                        }
                        transition = Some(GameUiTransition::ReturnToLauncher);
                    } else {
                        if let Some(sc) = scripts.take() {
                            sc.shutdown(sound_sys, ctx);
                        }
                        self.state = GameUiState::default();
                    }
                }
            }
        }
        transition
    }

    #[allow(clippy::too_many_arguments)]
    fn load_save_by_name(
        &mut self,
        game: &str,
        game_dir: &Path,
        saves_dir: &Path,
        raw_name: &str,
        shell: &Shell,
        start_weapon: StartWeapon,
        game_session: &mut Option<GameSession>,
        scripts: &mut Option<Scripts>,
        sound_sys: &mut SoundSystem,
        ctx: &mut EngineContext,
    ) -> Option<GameUiTransition> {
        let ext = saved_game_extension(game);
        let name = sanitize_save_name(raw_name, ext)?;
        let path = saves_dir.join(format!("{name}{ext}"));
        let mut saved = SavedGame::default();
        if !saved.read(&path) {
            shell.report(&format!("Noolith: can't read saved game {name}."), true);
            log_debug!("Noolith: failed reading {}", path.display());
            return None;
        }
        let target_game = if saved.game.is_empty() {
            game.to_owned()
        } else {
            saved.game.clone()
        };
        let target_dir = if target_game == game {
            game_dir.to_path_buf()
        } else {
            shell.game_dir(&target_game)
        };
        if self.music_end_secs.take().is_some() {
            sound_sys.stop_menu_music(ctx);
        }
        if let Some(sc) = scripts.take() {
            sc.shutdown(sound_sys, ctx);
        }
        let sess = match game_session.take() {
            Some(s) if s.matches_dir(&target_dir) => s,
            _ => GameSession::open(&target_dir, start_weapon),
        };
        sess.player
            .set_difficulty(difficulty_from_id(saved.difficulty));
        if saved.actor.is_empty() {
            sess.player.new_game_actor(None);
        } else {
            sess.player.set_actor_json(None, &saved.actor);
        }
        sess.player.set_world_json(&saved.world);
        sess.player.set_world_level(&saved.level);
        *game_session = Some(sess);

        let feet = space::position([
            saved.position[0] as f32,
            saved.position[1] as f32,
            saved.position[2] as f32,
        ]);
        self.death.reset();
        log_info!("Noolith: loading {name} ({})", saved.level);
        Some(GameUiTransition::LoadLevel {
            choice: LevelChoice {
                game: target_game,
                game_dir: target_dir,
                level: saved.level.clone(),
            },
            loaded_save: Some(LoadedSave {
                feet,
                yaw: (saved.yaw as f32).to_radians(),
                pitch: (saved.pitch as f32).to_radians(),
                game_time: saved.game_time,
                time_of_day: saved.time_of_day as f32,
                weather: saved.weather,
                difficulty: saved.difficulty,
                engine: saved.engine,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::ui::core::color_argb;

    #[test]
    fn clipped_draw_quad_crops_position_and_interpolates_uvs() {
        let quad = DrawQuad {
            texture: "ui\\atlas".to_owned(),
            screen: Rect::new(100.0, 200.0, 300.0, 300.0),
            texels: Rect::new(0.0, 0.0, 128.0, 64.0),
            color: color_argb(255, 255, 128, 64),
            clipped: true,
            scissor: Rect::new(150.0, 200.0, 250.0, 250.0),
            ..DrawQuad::default()
        };
        let sp = quad_to_sprite(&quad, 5, [256.0, 128.0], (1024, 768), 4, 1).expect("visible");
        assert_eq!(sp.position, Vec2::new(150.0, 200.0));
        assert_eq!(sp.size, Vec2::new(100.0, 50.0));
        // Unclipped UVs were [0.0..0.5, 0.0..0.5]; middle 50% horizontally -> [0.125..0.375], top 50% vertically -> [0.0..0.25].
        assert!((sp.uv_min.x - 0.125).abs() < 1e-5);
        assert!((sp.uv_max.x - 0.375).abs() < 1e-5);
        assert!((sp.uv_min.y - 0.0).abs() < 1e-5);
        assert!((sp.uv_max.y - 0.25).abs() < 1e-5);
    }

    #[test]
    fn save_names_strip_extension_and_reject_path_traversal() {
        assert_eq!(
            sanitize_save_name(" quicksave.scop ", ".scop").as_deref(),
            Some("quicksave")
        );
        assert_eq!(sanitize_save_name("../bad", ".scop"), None);
        assert_eq!(sanitize_save_name("..", ".scop"), None);
    }

    #[test]
    fn ultrawide_hud_preserves_16_9_aspect_and_anchors_corners_while_menus_center() {
        let (ui_x, ui_w, vh) = ui_canvas_metrics((3440, 1440));
        assert!((ui_w - 2560.0).abs() < 0.01);
        assert!((ui_x - 440.0).abs() < 0.01);
        assert_eq!(vh, 1440.0);
        assert_eq!(ui_logical_viewport((3440, 1440)), (2560, 1440));

        let left_hud = DrawQuad {
            texture: "ui\\hud".to_owned(),
            screen: Rect::new(10.0, 20.0, 110.0, 120.0),
            texels: Rect::new(0.0, 0.0, 100.0, 100.0),
            color: color_argb(255, 255, 255, 255),
            ..DrawQuad::default()
        };
        let sp_left =
            quad_to_sprite_aligned(&left_hud, 1, [256.0, 256.0], (3440, 1440), false, 10, 0)
                .expect("left HUD");
        // Left HUD anchors to x = 0 with 16:9 scale_x = 2560 / 1024 = 2.5 (never stretched to 3440 / 1024 = 3.359).
        assert!((sp_left.position.x - 25.0).abs() < 1e-4);
        assert!((sp_left.size.x - 250.0).abs() < 1e-4);

        let right_hud = DrawQuad {
            screen: Rect::new(900.0, 650.0, 1000.0, 750.0),
            ..left_hud.clone()
        };
        let sp_right =
            quad_to_sprite_aligned(&right_hud, 1, [256.0, 256.0], (3440, 1440), false, 10, 0)
                .expect("right HUD");
        // Right HUD right edge = 880 + 1000 * 2.5 = 3380 (60 px from 3440 right edge).
        assert!((sp_right.position.x + sp_right.size.x - 3380.0).abs() < 1e-3);

        let sp_menu =
            quad_to_sprite_aligned(&left_hud, 1, [256.0, 256.0], (3440, 1440), true, 10, 0)
                .expect("centered menu");
        assert!((sp_menu.position.x - (440.0 + 25.0)).abs() < 1e-4);
    }

    #[test]
    fn rotated_quarter_turned_and_additive_quads_map_to_gpu_sprite_fields() {
        let heading = DrawQuad {
            texture: "ui\\ui_hud".to_owned(),
            screen: Rect::new(80.0, 90.0, 100.0, 110.0),
            texels: Rect::new(0.0, 0.0, 32.0, 32.0),
            color: color_argb(255, 255, 255, 255),
            additive: true,
            clipped: true,
            circular_clip: false,
            scissor: Rect::new(20.0, 20.0, 180.0, 180.0),
            turn: -1,
            angle: 1.25,
        };
        let sp = quad_to_sprite(&heading, 7, [128.0, 128.0], (1024, 768), 12, 3)
            .expect("heading arrow inside minimap scissor");
        assert!((sp.rotation_rad - 1.25).abs() < 1e-6);
        assert_eq!(sp.uv_turn, 3);
        assert!(sp.additive);
        // Rotated quad preserves its un-cropped rectangle so rotation stays centered!
        assert_eq!(sp.position, Vec2::new(80.0, 90.0));
        assert_eq!(sp.size, Vec2::new(20.0, 20.0));

        let turned_list_icon = DrawQuad {
            texture: "ui\\ui_icon_equipment".to_owned(),
            screen: Rect::new(100.0, 100.0, 200.0, 200.0),
            texels: Rect::new(0.0, 0.0, 64.0, 64.0),
            color: color_argb(255, 255, 255, 255),
            clipped: true,
            scissor: Rect::new(100.0, 100.0, 150.0, 200.0),
            turn: 1,
            ..DrawQuad::default()
        };
        let sp_turn =
            quad_to_sprite(&turned_list_icon, 3, [128.0, 128.0], (1024, 768), 15, 0).expect("icon");
        assert_eq!(sp_turn.uv_turn, 1);
        assert_eq!(sp_turn.size, Vec2::new(50.0, 100.0));
        assert!((sp_turn.uv_min.x - 0.0).abs() < 1e-5);
        assert!((sp_turn.uv_max.x - 0.5).abs() < 1e-5);
        assert!((sp_turn.uv_min.y - 0.25).abs() < 1e-5);
        assert!((sp_turn.uv_max.y - 0.5).abs() < 1e-5);
    }
}
