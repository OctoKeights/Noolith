//! GPU texture enhancing for background game conversions: the Bevy port of
//! `NoolithGpuTextures.cpp` and `Shaders/NoolithTextures.usf` (on the
//! `unreal-last` branch).
//!
//! When `noolith.GpuTextures` is on (default `1`), BC1, BC3, BC4 and BC5 world
//! textures are upscaled (4x4 Catmull-Rom wrapping bicubic), sharpened and
//! contrast-adjusted, box-downsampled into their mip chain, and block-compressed
//! on the GPU. Worker threads serialize on `GpuTextureEnhancer::scratch` so one
//! texture runs on the GPU at a time while reusing growable GPU buffers across
//! the whole conversion. If `noolith.GpuTextures` is off or a job exceeds device
//! limits, `enhance` returns `None` and `noolith_data::texture_enhance` runs on
//! the CPU instead.

use std::borrow::Cow;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{
    BindGroupEntry, BindGroupLayout, BindGroupLayoutEntry, BindingResource, BindingType, Buffer,
    BufferBinding, BufferBindingType, BufferDescriptor, BufferInitDescriptor, BufferUsages,
    CommandEncoderDescriptor, ComputePassDescriptor, ComputePipeline, MapMode,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PollType, RawComputePipelineDescriptor,
    ShaderModuleDescriptor, ShaderSource, ShaderStages,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};

use noolith_data::texture::{NtexMip, PixelFormat};
use noolith_data::texture_enhance::{GpuTextureFn, GpuTextureJob, GpuTextureResult};

use crate::shell::Shell;

const SHADER_SOURCE: &str = include_str!("shaders/texture_enhance.wesl");
const PARAMS_SIZE: u64 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MipInfo {
    width: u32,
    height: u32,
    word_offset: u32,
    words: u32,
}

/// Builds the mip chain layout matching `NoolithGpuTextures::Run` and
/// `noolith_data::texture_enhance::enhance_texture`.
fn build_mip_chain(
    top_w: u32,
    top_h: u32,
    mip_count: u32,
    format: PixelFormat,
) -> Option<(Vec<MipInfo>, u32)> {
    let block_words = match format {
        PixelFormat::Bc1 | PixelFormat::Bc4 => 2u32,
        PixelFormat::Bc3 | PixelFormat::Bc5 => 4u32,
        _ => return None,
    };
    let mut mips = Vec::with_capacity(mip_count as usize);
    let mut w = top_w;
    let mut h = top_h;
    let mut total_words = 0u32;
    for _ in 0..mip_count {
        let blocks = w.div_ceil(4).checked_mul(h.div_ceil(4))?;
        let count = blocks.checked_mul(block_words)?;
        let next_total = total_words.checked_add(count)?;
        mips.push(MipInfo {
            width: w,
            height: h,
            word_offset: total_words,
            words: count,
        });
        total_words = next_total;
        if w == 1 && h == 1 {
            break;
        }
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    Some((mips, total_words))
}

#[derive(Clone, Copy, Default)]
struct PassParams {
    src_size: [u32; 2],
    dst_size: [u32; 2],
    scale: u32,
    format: u32,
    word_offset: u32,
    amount: f32,
    contrast: f32,
}

impl PassParams {
    fn write_bytes(&self, dst: &mut [u8]) {
        dst[0..4].copy_from_slice(&self.src_size[0].to_le_bytes());
        dst[4..8].copy_from_slice(&self.src_size[1].to_le_bytes());
        dst[8..12].copy_from_slice(&self.dst_size[0].to_le_bytes());
        dst[12..16].copy_from_slice(&self.dst_size[1].to_le_bytes());
        dst[16..20].copy_from_slice(&self.scale.to_le_bytes());
        dst[20..24].copy_from_slice(&self.format.to_le_bytes());
        dst[24..28].copy_from_slice(&self.word_offset.to_le_bytes());
        dst[28..32].copy_from_slice(&0u32.to_le_bytes());
        dst[32..36].copy_from_slice(&self.amount.to_le_bytes());
        dst[36..40].copy_from_slice(&self.contrast.to_le_bytes());
        dst[40..48].fill(0);
    }
}

#[derive(Default)]
struct GpuScratch {
    img_a: Option<(Buffer, u64)>,
    img_b: Option<(Buffer, u64)>,
    blocks: Option<(Buffer, u64)>,
    readback: Option<(Buffer, u64)>,
}

impl GpuScratch {
    fn ensure_buffer(
        slot: &mut Option<(Buffer, u64)>,
        device: &RenderDevice,
        min_bytes: u64,
        usage: BufferUsages,
        label: &'static str,
    ) -> Buffer {
        let needed = min_bytes.max(16);
        if let Some((buf, cap)) = slot
            && *cap >= needed
        {
            return buf.clone();
        }
        let cap = needed.next_power_of_two().max(256);
        let buf = device.create_buffer(&BufferDescriptor {
            label: Some(label),
            size: cap,
            usage,
            mapped_at_creation: false,
        });
        *slot = Some((buf.clone(), cap));
        buf
    }
}

/// Compiled compute pipelines and reusable scratch buffers for
/// `NoolithGpuEnhanceTexture`.
pub struct GpuTextureEnhancer {
    device: RenderDevice,
    queue: RenderQueue,
    enabled: Arc<AtomicBool>,
    upscale_layout: BindGroupLayout,
    image_layout: BindGroupLayout,
    compress_layout: BindGroupLayout,
    upscale_pipe: ComputePipeline,
    sharpen_pipe: ComputePipeline,
    downsample_pipe: ComputePipeline,
    compress_pipe: ComputePipeline,
    uniform_stride: u64,
    max_binding_bytes: u64,
    max_buffer_bytes: u64,
    scratch: Mutex<GpuScratch>,
}

fn storage_entry(binding: u32, read_only: bool) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::COMPUTE,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::COMPUTE,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: NonZeroU64::new(PARAMS_SIZE),
        },
        count: None,
    }
}

impl GpuTextureEnhancer {
    /// Compiles `shaders/texture_enhance.wesl` on `device`. Returns `None` if
    /// the device lacks storage buffer support for compute shaders.
    pub fn new(
        device: RenderDevice,
        queue: RenderQueue,
        enabled: Arc<AtomicBool>,
    ) -> Option<Arc<GpuTextureEnhancer>> {
        let limits = device.limits();
        if limits.max_storage_buffers_per_shader_stage < 2
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
        {
            return None;
        }

        let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
            label: Some("noolith_texture_enhance"),
            source: ShaderSource::Wgsl(Cow::Borrowed(SHADER_SOURCE)),
        });

        let upscale_layout = device.create_bind_group_layout(
            "noolith_tex_upscale_bgl",
            &[
                storage_entry(0, true),
                storage_entry(1, false),
                uniform_entry(4),
            ],
        );
        let image_layout = device.create_bind_group_layout(
            "noolith_tex_image_bgl",
            &[
                storage_entry(2, true),
                storage_entry(1, false),
                uniform_entry(4),
            ],
        );
        let compress_layout = device.create_bind_group_layout(
            "noolith_tex_compress_bgl",
            &[
                storage_entry(2, true),
                storage_entry(3, false),
                uniform_entry(4),
            ],
        );

        let make_pipe = |label: &'static str, layout: &BindGroupLayout, entry: &'static str| {
            let pl = device.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout.value())],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&RawComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                module: &module,
                entry_point: Some(entry),
                compilation_options: PipelineCompilationOptions::default(),
                cache: None,
            })
        };

        let upscale_pipe = make_pipe("noolith_tex_upscale", &upscale_layout, "upscale_cs");
        let sharpen_pipe = make_pipe("noolith_tex_sharpen", &image_layout, "sharpen_cs");
        let downsample_pipe = make_pipe("noolith_tex_downsample", &image_layout, "downsample_cs");
        let compress_pipe = make_pipe("noolith_tex_compress", &compress_layout, "compress_cs");

        let align = u64::from(limits.min_uniform_buffer_offset_alignment.max(16));
        let uniform_stride = PARAMS_SIZE.div_ceil(align) * align;

        Some(Arc::new(GpuTextureEnhancer {
            device,
            queue,
            enabled,
            upscale_layout,
            image_layout,
            compress_layout,
            upscale_pipe,
            sharpen_pipe,
            downsample_pipe,
            compress_pipe,
            uniform_stride,
            max_binding_bytes: limits.max_storage_buffer_binding_size,
            max_buffer_bytes: limits.max_buffer_size,
            scratch: Mutex::new(GpuScratch::default()),
        }))
    }

    /// Enhances and block-compresses one texture on the GPU (`NoolithGpuEnhanceTexture`).
    pub fn enhance(&self, job: &GpuTextureJob) -> Option<GpuTextureResult> {
        if !self.enabled.load(Ordering::Relaxed)
            || job.width == 0
            || job.height == 0
            || job.scale == 0
            || job.mip_count == 0
        {
            return None;
        }
        let src_pixels = usize::try_from(job.width)
            .ok()?
            .checked_mul(usize::try_from(job.height).ok()?)?;
        if job.rgba.len() != src_pixels.checked_mul(4)? {
            return None;
        }
        let top_w = job.width.checked_mul(job.scale)?;
        let top_h = job.height.checked_mul(job.scale)?;
        let (mips, total_words) = build_mip_chain(top_w, top_h, job.mip_count, job.format)?;
        if mips.is_empty() || total_words == 0 {
            return None;
        }

        let src_bytes = job.rgba.len() as u64;
        let top_bytes = u64::from(top_w)
            .checked_mul(u64::from(top_h))?
            .checked_mul(16)?;
        let blocks_bytes = u64::from(total_words).checked_mul(4)?;
        let limit = self.max_binding_bytes.min(self.max_buffer_bytes);
        if src_bytes > limit || top_bytes > limit || blocks_bytes > limit {
            return None;
        }

        let do_sharpen = job.colour && (job.sharpen > 0.0 || job.contrast != 1.0);
        let second_bytes = if do_sharpen {
            top_bytes
        } else if mips.len() > 1 {
            u64::from(mips[1].width) * u64::from(mips[1].height) * 16
        } else {
            16
        };

        // Build dynamic-offset uniform table for every pass of this job.
        let pass_count = 1 + usize::from(do_sharpen) + mips.len().saturating_sub(1) + mips.len();
        let stride = self.uniform_stride as usize;
        let mut param_bytes = vec![0u8; pass_count * stride];
        let mut next_pass = 0usize;
        let mut push_params = |p: PassParams| -> u32 {
            let offset = next_pass * stride;
            p.write_bytes(&mut param_bytes[offset..offset + PARAMS_SIZE as usize]);
            next_pass += 1;
            offset as u32
        };

        let upscale_off = push_params(PassParams {
            src_size: [job.width, job.height],
            dst_size: [top_w, top_h],
            scale: job.scale,
            ..PassParams::default()
        });
        let sharpen_off = do_sharpen.then(|| {
            push_params(PassParams {
                src_size: [top_w, top_h],
                amount: job.sharpen,
                contrast: job.contrast,
                ..PassParams::default()
            })
        });
        let format_id = job.format as u32;
        let mut mip_passes = Vec::with_capacity(mips.len());
        for (idx, mip) in mips.iter().enumerate() {
            let down_off = (idx > 0).then(|| {
                push_params(PassParams {
                    src_size: [mips[idx - 1].width, mips[idx - 1].height],
                    dst_size: [mip.width, mip.height],
                    ..PassParams::default()
                })
            });
            let comp_off = push_params(PassParams {
                src_size: [mip.width, mip.height],
                format: format_id,
                word_offset: mip.word_offset,
                ..PassParams::default()
            });
            mip_passes.push((down_off, comp_off, mip));
        }

        // One texture at a time on the GPU (converter worker threads wait here).
        let mut scratch = self.scratch.lock().unwrap_or_else(PoisonError::into_inner);

        let src_buf = self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("noolith_tex_src"),
            contents: &job.rgba,
            usage: BufferUsages::STORAGE,
        });
        let params_buf = self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("noolith_tex_params"),
            contents: &param_bytes,
            usage: BufferUsages::UNIFORM,
        });
        let img_a = GpuScratch::ensure_buffer(
            &mut scratch.img_a,
            &self.device,
            top_bytes,
            BufferUsages::STORAGE,
            "noolith_tex_img_a",
        );
        let img_b = GpuScratch::ensure_buffer(
            &mut scratch.img_b,
            &self.device,
            second_bytes,
            BufferUsages::STORAGE,
            "noolith_tex_img_b",
        );
        let blocks_buf = GpuScratch::ensure_buffer(
            &mut scratch.blocks,
            &self.device,
            blocks_bytes,
            BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            "noolith_tex_blocks",
        );
        let readback_buf = GpuScratch::ensure_buffer(
            &mut scratch.readback,
            &self.device,
            blocks_bytes,
            BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            "noolith_tex_readback",
        );

        let param_binding = || {
            BindingResource::Buffer(BufferBinding {
                buffer: &params_buf,
                offset: 0,
                size: NonZeroU64::new(PARAMS_SIZE),
            })
        };

        let upscale_bg = self.device.create_bind_group(
            "noolith_tex_upscale_bg",
            &self.upscale_layout,
            &[
                BindGroupEntry {
                    binding: 0,
                    resource: src_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: img_a.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: param_binding(),
                },
            ],
        );
        let a_to_b_bg = self.device.create_bind_group(
            "noolith_tex_a_to_b_bg",
            &self.image_layout,
            &[
                BindGroupEntry {
                    binding: 2,
                    resource: img_a.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: img_b.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: param_binding(),
                },
            ],
        );
        let b_to_a_bg = self.device.create_bind_group(
            "noolith_tex_b_to_a_bg",
            &self.image_layout,
            &[
                BindGroupEntry {
                    binding: 2,
                    resource: img_b.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: img_a.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: param_binding(),
                },
            ],
        );
        let comp_a_bg = self.device.create_bind_group(
            "noolith_tex_comp_a_bg",
            &self.compress_layout,
            &[
                BindGroupEntry {
                    binding: 2,
                    resource: img_a.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: blocks_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: param_binding(),
                },
            ],
        );
        let comp_b_bg = self.device.create_bind_group(
            "noolith_tex_comp_b_bg",
            &self.compress_layout,
            &[
                BindGroupEntry {
                    binding: 2,
                    resource: img_b.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: blocks_buf.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: param_binding(),
                },
            ],
        );

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("noolith_tex_enhance"),
            });

        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("noolith_tex_upscale"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.upscale_pipe);
            pass.set_bind_group(0, &upscale_bg, &[upscale_off]);
            pass.dispatch_workgroups(top_w.div_ceil(8), top_h.div_ceil(8), 1);
        }

        // `in_b == false` means current mip lives in `img_a`; `true` means `img_b`.
        let mut in_b = false;
        if let Some(off) = sharpen_off {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("noolith_tex_sharpen"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.sharpen_pipe);
            pass.set_bind_group(0, &a_to_b_bg, &[off]);
            pass.dispatch_workgroups(top_w.div_ceil(8), top_h.div_ceil(8), 1);
            in_b = true;
        }

        for (down_off, comp_off, mip) in mip_passes {
            if let Some(off) = down_off {
                let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                    label: Some("noolith_tex_downsample"),
                    timestamp_writes: None,
                });
                pass.set_pipeline(&self.downsample_pipe);
                let bg = if in_b { &b_to_a_bg } else { &a_to_b_bg };
                pass.set_bind_group(0, bg, &[off]);
                pass.dispatch_workgroups(mip.width.div_ceil(8), mip.height.div_ceil(8), 1);
                in_b = !in_b;
            }
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                label: Some("noolith_tex_compress"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.compress_pipe);
            let bg = if in_b { &comp_b_bg } else { &comp_a_bg };
            pass.set_bind_group(0, bg, &[comp_off]);
            pass.dispatch_workgroups(
                mip.width.div_ceil(4).div_ceil(8),
                mip.height.div_ceil(4).div_ceil(8),
                1,
            );
        }

        encoder.copy_buffer_to_buffer(&blocks_buf, 0, &readback_buf, 0, blocks_bytes);
        let submission = self.queue.submit([encoder.finish()]);

        let ready = Arc::new(AtomicBool::new(false));
        let ok = Arc::new(AtomicBool::new(false));
        let ready_cb = Arc::clone(&ready);
        let ok_cb = Arc::clone(&ok);
        readback_buf
            .slice(..blocks_bytes)
            .map_async(MapMode::Read, move |res| {
                ok_cb.store(res.is_ok(), Ordering::Release);
                ready_cb.store(true, Ordering::Release);
            });

        let _ = self.device.poll(PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(120)),
        });

        if !ready.load(Ordering::Acquire) || !ok.load(Ordering::Acquire) {
            return None;
        }
        let data = {
            let Ok(view) = readback_buf.slice(..blocks_bytes).get_mapped_range() else {
                readback_buf.unmap();
                return None;
            };
            view.to_vec()
        };
        readback_buf.unmap();

        let out_mips = mips
            .into_iter()
            .map(|m| NtexMip {
                width: m.width,
                height: m.height,
                depth: 1,
                reserved: 0,
                data_size: u64::from(m.words) * 4,
            })
            .collect();

        Some(GpuTextureResult {
            width: top_w,
            height: top_h,
            mips: out_mips,
            data,
        })
    }

    /// Returns a [`GpuTextureFn`] closure suitable for [`ConversionOptions::gpu_textures`].
    pub fn into_callback(self: Arc<Self>) -> Arc<GpuTextureFn> {
        Arc::new(move |job| self.enhance(job))
    }
}

#[derive(Resource)]
struct GpuTexturesToggle(Arc<AtomicBool>);

pub struct GpuTexturesPlugin;

impl Plugin for GpuTexturesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, sync_gpu_textures_setting);
    }

    fn finish(&self, app: &mut App) {
        let Some((device, queue)) = app.get_sub_app(RenderApp).and_then(|render| {
            let world = render.world();
            Some((
                world.get_resource::<RenderDevice>()?.clone(),
                world.get_resource::<RenderQueue>()?.clone(),
            ))
        }) else {
            return;
        };

        let initial_on = app
            .world()
            .get_resource::<Shell>()
            .is_none_or(|shell| shell.settings.is_on("noolith.GpuTextures"));
        let enabled = Arc::new(AtomicBool::new(initial_on));
        if let Some(enhancer) = GpuTextureEnhancer::new(device, queue, Arc::clone(&enabled)) {
            if let Some(mut shell) = app.world_mut().get_resource_mut::<Shell>() {
                shell.set_gpu_textures(enhancer.into_callback());
            }
            app.insert_resource(GpuTexturesToggle(enabled));
        }
    }
}

fn sync_gpu_textures_setting(shell: Res<Shell>, toggle: Option<Res<GpuTexturesToggle>>) {
    if let Some(toggle) = toggle {
        toggle.0.store(
            shell.settings.is_on("noolith.GpuTextures"),
            Ordering::Relaxed,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::renderer::initialize_renderer;
    use bevy::render::settings::{Backends, WgpuSettings};
    use bevy::tasks::block_on;
    use noolith_data::texture::{TextureImage, TextureKind, TextureRole, write_ntex};
    use noolith_data::texture_enhance::{TextureEnhanceOptions, decode_ntex, enhance_texture};

    #[test]
    fn mip_chain_matches_ntex_block_counts() {
        let (mips, words) = build_mip_chain(16, 8, 10, PixelFormat::Bc1).unwrap();
        assert_eq!(mips.len(), 5);
        assert_eq!((mips[0].width, mips[0].height, mips[0].words), (16, 8, 16));
        assert_eq!((mips[1].width, mips[1].height, mips[1].words), (8, 4, 4));
        assert_eq!((mips[2].width, mips[2].height, mips[2].words), (4, 2, 2));
        assert_eq!((mips[3].width, mips[3].height, mips[3].words), (2, 1, 2));
        assert_eq!((mips[4].width, mips[4].height, mips[4].words), (1, 1, 2));
        assert_eq!(words, 26);
        assert!(build_mip_chain(16, 16, 4, PixelFormat::Bc7).is_none());
    }

    #[test]
    fn gpu_enhancer_matches_cpu_across_bc_formats() {
        let Ok(resources) = std::panic::catch_unwind(|| {
            let settings = WgpuSettings::default();
            let backends = settings.backends.unwrap_or(Backends::all());
            block_on(initialize_renderer(backends, None, &settings))
        }) else {
            // Headless CI runners before Vulkan drivers are installed have no adapter.
            return;
        };

        let enabled = Arc::new(AtomicBool::new(true));
        let enhancer = GpuTextureEnhancer::new(resources.0, resources.1, Arc::clone(&enabled))
            .expect("compute pipelines compile on GPU");
        let callback = enhancer.into_callback();

        // Build an 8x8 patterned RGBA8 source image.
        let mut rgba = Vec::with_capacity(8 * 8 * 4);
        for y in 0..8u8 {
            for x in 0..8u8 {
                rgba.extend_from_slice(&[
                    x.saturating_mul(32),
                    y.saturating_mul(28),
                    180u8.saturating_sub(x * 12 + y * 10),
                    if (x + y) % 3 == 0 { 96 } else { 255 },
                ]);
            }
        }
        let base_image = |has_alpha: bool, format: PixelFormat| {
            let mut img = TextureImage {
                format: PixelFormat::Rgba8,
                kind: TextureKind::Texture2D,
                width: 8,
                height: 8,
                depth: 1,
                faces: 1,
                has_alpha,
                mips: vec![NtexMip {
                    width: 8,
                    height: 8,
                    depth: 1,
                    reserved: 0,
                    data_size: 8 * 8 * 4,
                }],
                data: rgba.clone(),
                ..TextureImage::default()
            };
            if matches!(format, PixelFormat::Bc4 | PixelFormat::Bc5) {
                // Encode once on CPU to get a BC4/BC5 input texture to enhance.
                let mut seed = img.clone();
                seed.format = PixelFormat::Rgba8;
                let opts = TextureEnhanceOptions {
                    enabled: true,
                    scale: 1,
                    sharpen: 0.0,
                    contrast: 1.0,
                    max_size: 4096,
                    gpu: None,
                };
                let _ = enhance_texture(&mut seed, TextureRole::Normal, &opts);
                // Build single-mip BC4 / BC5 directly via GpuTextureJob to exercise those kernels too.
                let job = GpuTextureJob {
                    width: 8,
                    height: 8,
                    rgba: rgba.clone(),
                    scale: 1,
                    colour: false,
                    sharpen: 0.0,
                    contrast: 1.0,
                    format,
                    mip_count: 1,
                };
                let res = callback(&job).expect("seed BC4/BC5 on GPU");
                img.format = format;
                img.mips = res.mips;
                img.data = res.data;
            }
            img
        };

        for (format, has_alpha, role) in [
            (PixelFormat::Bc1, false, TextureRole::Diffuse),
            (PixelFormat::Bc3, true, TextureRole::Diffuse),
            (PixelFormat::Bc4, false, TextureRole::Bump),
            (PixelFormat::Bc5, false, TextureRole::Normal),
        ] {
            let mut src = base_image(has_alpha, format);
            if format == PixelFormat::Bc1 {
                // Opaque alpha so RGBA8 -> BC1 path is selected.
                for chunk in src.data.as_chunks_mut::<4>().0 {
                    chunk[3] = 255;
                }
            }
            let mut gpu_img = src.clone();
            let mut cpu_img = src;

            assert!(
                enhance_texture(
                    &mut gpu_img,
                    role,
                    &TextureEnhanceOptions {
                        gpu: Some(Arc::clone(&callback)),
                        ..TextureEnhanceOptions::default()
                    },
                )
                .unwrap()
            );
            assert!(
                enhance_texture(&mut cpu_img, role, &TextureEnhanceOptions::default()).unwrap()
            );

            assert_eq!(gpu_img.format, format);
            assert_eq!(gpu_img.width, 16);
            assert_eq!(gpu_img.height, 16);
            assert_eq!(gpu_img.mips, cpu_img.mips);
            assert_eq!(gpu_img.data.len(), cpu_img.data.len());

            // Both decode cleanly via `decode_ntex` and agree closely pixel-for-pixel
            // (range-fit GPU BC vs rgbcx CPU BC).
            let gpu_dec = decode_ntex(&write_ntex(&gpu_img, role)).unwrap();
            let cpu_dec = decode_ntex(&write_ntex(&cpu_img, role)).unwrap();
            assert_eq!(gpu_dec.bgra.len(), cpu_dec.bgra.len());
            let mean_abs: f64 = gpu_dec
                .bgra
                .iter()
                .zip(&cpu_dec.bgra)
                .map(|(&a, &b)| f64::from(a.abs_diff(b)))
                .sum::<f64>()
                / gpu_dec.bgra.len() as f64;
            assert!(
                mean_abs < 12.0,
                "format {format:?} mean abs channel diff too high: {mean_abs:.2}"
            );
        }

        // Turning off the toggle makes the callback decline so the caller uses CPU.
        enabled.store(false, Ordering::Relaxed);
        let dummy = GpuTextureJob {
            width: 4,
            height: 4,
            rgba: vec![255; 64],
            scale: 2,
            colour: true,
            sharpen: 0.5,
            contrast: 1.05,
            format: PixelFormat::Bc1,
            mip_count: 4,
        };
        assert!(callback(&dummy).is_none());
    }
}
