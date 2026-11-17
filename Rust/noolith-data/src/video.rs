//! The games' videos (.ogm: Ogg with a Theora video stream), as X-Ray plays
//! them on its UI and level surfaces (OpenXRay xrEngine/xrTheora_Surface and
//! xrTheora_Stream). The port of `Converter/NoolithData/src/Video.cpp`.
//!
//! A video is decoded frame by frame by the time played, looping, into a BGRA
//! picture the size X-Ray gives the surface: the next powers of two, with the
//! video in the top-left corner (the UI's texture rects count texels of it). A
//! "<name>#alpha.ogm" next to a video carries its alpha, as brightness.
//!
//! The C++ decodes with libogg and libtheora, two third-party C libraries. This
//! decodes with `ogg-rs` and `theora-rs`, the ports of those to Rust, which
//! give the same pictures. So where the C++ has a build without them in which
//! no video opens, the Rust always has a decoder.

use crate::cpp::{f64_to_int, f64_to_u32};
use ogg_rs::{Packet, StreamState, SyncState};
use theora_rs::{Comment, DecCtx, Info, PixelFmt, SetupInfo, decode_headerin};

fn next_pow2(v: i32) -> i32 {
    let mut p = 1;
    while p < v {
        p <<= 1;
    }
    p
}

/// One Theora stream: its packets (the file demuxed once), the decoder and the
/// frame shown.
struct Stream {
    /// One packet per frame (empty for the same picture again).
    frames: Vec<Vec<u8>>,
    info: Info,
    setup: Option<SetupInfo>,
    decoder: Option<DecCtx>,
    /// The frame decoded last.
    current: i32,
    has_picture: bool,
}

fn packet(bytes: &[u8], number: i64, first: bool) -> Packet<'_> {
    Packet {
        packet: bytes,
        b_o_s: i64::from(first),
        e_o_s: 0,
        granulepos: -1,
        packetno: number,
    }
}

impl Stream {
    fn open(bytes: &[u8]) -> Result<Stream, String> {
        // The three header packets.
        let mut headers: Vec<Vec<u8>> = Vec::new();
        let mut frames: Vec<Vec<u8>> = Vec::new();
        // Demux every page of the file, and take the first stream whose first packet is
        // a Theora header.
        let mut sync = SyncState::new();
        sync.write(bytes);
        let mut stream: Option<StreamState> = None;
        loop {
            let (got, page) = sync.pageout();
            if got == 0 {
                break;
            }
            // Otherwise bytes were skipped to the next page.
            let Some(page) = page else { continue };
            match &mut stream {
                None => {
                    if !page.bos() {
                        continue;
                    }
                    let mut probe = StreamState::new(page.serialno());
                    probe.pagein(&page);
                    let theora = matches!(probe.packetpeek(),
                        (1, Some(first)) if first.packet.len() >= 7 && first.packet[0] == 0x80 && &first.packet[1..7] == b"theora");
                    if !theora {
                        continue;
                    }
                    stream = Some(probe);
                }
                Some(stream) => {
                    if i64::from(page.serialno()) != stream.serialno() {
                        continue;
                    }
                    stream.pagein(&page);
                }
            }
            let Some(stream) = stream.as_mut() else {
                continue;
            };
            while let (1, Some(packet)) = stream.packetout() {
                let data = packet.packet.to_vec();
                if headers.len() < 3 && !data.is_empty() && data[0] & 0x80 != 0 {
                    headers.push(data);
                } else {
                    frames.push(data);
                }
            }
        }
        if headers.len() < 3 {
            return Err("no Theora video stream".to_string());
        }

        let mut info = Info::new();
        let mut comment = Comment::new();
        let mut setup = None;
        for (i, header) in headers.iter().enumerate() {
            if decode_headerin(
                &mut info,
                &mut comment,
                &mut setup,
                &packet(header, i as i64, i == 0),
            ) < 0
            {
                return Err("bad Theora headers".to_string());
            }
        }
        if frames.is_empty() || info.fps_numerator == 0 || info.fps_denominator == 0 {
            return Err("no frames".to_string());
        }
        let mut stream = Stream {
            frames,
            info,
            setup,
            decoder: None,
            current: -1,
            has_picture: false,
        };
        // Where no decoder can be made, the C++ fails without a reason given.
        if !stream.restart() {
            return Err(String::new());
        }
        Ok(stream)
    }

    fn restart(&mut self) -> bool {
        self.decoder = self
            .setup
            .as_ref()
            .and_then(|setup| DecCtx::alloc(&self.info, setup));
        self.current = -1;
        self.decoder.is_some()
    }

    fn fps(&self) -> f64 {
        f64::from(self.info.fps_numerator) / f64::from(self.info.fps_denominator)
    }

    /// Decodes up to frame `target`, from the start again if it's behind. Returns
    /// true if the picture changed.
    fn seek(&mut self, target: i32) -> bool {
        let target = target.clamp(0, self.frames.len() as i32 - 1);
        if target == self.current {
            return false;
        }
        if target < self.current && !self.restart() {
            return false;
        }
        let Some(decoder) = self.decoder.as_mut() else {
            return false;
        };
        let mut changed = false;
        while self.current < target {
            self.current += 1;
            let p = packet(
                &self.frames[self.current as usize],
                i64::from(self.current) + 3,
                false,
            );
            let result = decoder.packetin(&p, None);
            if result == 0 {
                changed = true; // a new picture (TH_DUPFRAME: the same one again)
            }
        }
        if changed {
            self.has_picture = true;
        }
        changed
    }
}

/// A video being played: see the module's description.
#[derive(Default)]
pub struct TheoraVideo {
    color: Option<Stream>,
    alpha: Option<Stream>,
    pixels: Vec<u8>,
}

impl TheoraVideo {
    pub fn new() -> TheoraVideo {
        TheoraVideo::default()
    }

    /// Returns true when this build can decode videos at all: always, here.
    pub fn supported() -> bool {
        true
    }

    /// Opens a video from the file's bytes. Returns an error, with the reason, if
    /// it has no Theora stream.
    pub fn open(&mut self, bytes: &[u8]) -> Result<(), String> {
        let stream = Stream::open(bytes)?;
        self.color = Some(stream);
        self.alpha = None;
        self.pixels.clear();
        self.pixels.resize(
            self.surface_width() as usize * self.surface_height() as usize * 4,
            0,
        );
        self.update(0, true);
        Ok(())
    }

    /// Opens the alpha video ("#alpha.ogm"), of the same size and length, whose
    /// brightness becomes the alpha.
    pub fn open_alpha(&mut self, bytes: &[u8]) -> bool {
        let Some(color) = &self.color else {
            return false;
        };
        let Ok(mut stream) = Stream::open(bytes) else {
            return false;
        };
        if stream.info.pic_width != color.info.pic_width
            || stream.info.pic_height != color.info.pic_height
        {
            return false;
        }
        stream.seek(color.current.max(0));
        self.alpha = Some(stream);
        self.convert();
        true
    }

    /// Returns the video's own size, and the surface's (the next powers of two).
    pub fn width(&self) -> i32 {
        self.color
            .as_ref()
            .map_or(0, |color| color.info.pic_width as i32)
    }

    pub fn height(&self) -> i32 {
        self.color
            .as_ref()
            .map_or(0, |color| color.info.pic_height as i32)
    }

    pub fn surface_width(&self) -> i32 {
        next_pow2(self.width().max(1))
    }

    pub fn surface_height(&self) -> i32 {
        next_pow2(self.height().max(1))
    }

    pub fn fps(&self) -> f64 {
        self.color.as_ref().map_or(0.0, Stream::fps)
    }

    pub fn duration_ms(&self) -> u32 {
        self.color.as_ref().map_or(0, |color| {
            f64_to_u32((color.frames.len() as f64 * 1000.0 / color.fps()).floor())
        })
    }

    /// Brings the picture to the frame playing `time_ms` after the start, looping
    /// when looped and otherwise holding the last frame. Returns true if the
    /// picture changed.
    pub fn update(&mut self, time_ms: u32, looped: bool) -> bool {
        let total = self.duration_ms().max(1);
        let Some(color) = self.color.as_mut() else {
            return false;
        };
        let t = if looped {
            time_ms % total
        } else {
            time_ms.min(total - 1)
        };
        let frame = f64_to_int((f64::from(t) * color.fps() / 1000.0).floor());
        let mut changed = color.seek(frame);
        if let Some(alpha) = self.alpha.as_mut() {
            changed |= alpha.seek(frame);
        }
        if changed {
            self.convert();
        }
        changed
    }

    /// Returns the surface: `surface_width` x `surface_height` BGRA bytes (rows top
    /// to bottom).
    pub fn bgra(&self) -> &[u8] {
        &self.pixels
    }

    fn convert(&mut self) {
        let Some(color) = &self.color else { return };
        if !color.has_picture {
            return;
        }
        let Some(decoder) = &color.decoder else {
            return;
        };
        // YCbCr (BT.601, video range) to BGRA, the picture region only, as
        // `CTheoraSurface` does it.
        let info = &color.info;
        let x_shift = if info.pixel_fmt == PixelFmt::Pf444 {
            0
        } else {
            1
        };
        let y_shift = if info.pixel_fmt == PixelFmt::Pf420 {
            1
        } else {
            0
        };
        let p = decoder.ycbcr_out();
        let width = info.pic_width as usize;
        let height = info.pic_height as usize;
        let surface_width = next_pow2((info.pic_width as i32).max(1)) as usize;
        let px = info.pic_x as usize;
        let py = info.pic_y as usize;
        let clamp = |v: i32| v.clamp(0, 255) as u8;
        for y in 0..height {
            let luma = &p[0].data[(py + y) * p[0].stride as usize..];
            let cb = &p[1].data[((py + y) >> y_shift) * p[1].stride as usize..];
            let cr = &p[2].data[((py + y) >> y_shift) * p[2].stride as usize..];
            let out = &mut self.pixels[y * surface_width * 4..];
            for x in 0..width {
                let c = i32::from(luma[px + x]) - 16;
                let d = i32::from(cb[(px + x) >> x_shift]) - 128;
                let e = i32::from(cr[(px + x) >> x_shift]) - 128;
                out[x * 4 + 2] = clamp((298 * c + 409 * e + 128) >> 8);
                out[x * 4 + 1] = clamp((298 * c - 100 * d - 208 * e + 128) >> 8);
                out[x * 4] = clamp((298 * c + 516 * d + 128) >> 8);
                out[x * 4 + 3] = 255;
            }
        }
        let Some(alpha) = &self.alpha else { return };
        if !alpha.has_picture {
            return;
        }
        let Some(decoder) = &alpha.decoder else {
            return;
        };
        let a = decoder.ycbcr_out();
        let ax = alpha.info.pic_x as usize;
        let ay = alpha.info.pic_y as usize;
        for y in 0..height {
            let luma = &a[0].data[(ay + y) * a[0].stride as usize..];
            let out = &mut self.pixels[y * surface_width * 4..];
            for x in 0..width {
                out[x * 4 + 3] = clamp((i32::from(luma[ax + x]) - 16) * 255 / 219);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_a_video() {
        let mut video = TheoraVideo::new();
        assert_eq!(
            video.open(b"not an Ogg file at all").unwrap_err(),
            "no Theora video stream"
        );
        assert_eq!(video.open(&[]).unwrap_err(), "no Theora video stream");
        assert_eq!(
            (
                video.width(),
                video.height(),
                video.surface_width(),
                video.surface_height()
            ),
            (0, 0, 1, 1)
        );
        assert_eq!((video.fps(), video.duration_ms()), (0.0, 0));
        assert!(!video.update(100, true));
        assert!(!video.open_alpha(&[]));
        assert!(video.bgra().is_empty());
        assert!(TheoraVideo::supported());
    }

    #[test]
    fn surface_sizes() {
        for (size, surface) in [
            (1, 1),
            (2, 2),
            (3, 4),
            (640, 1024),
            (1024, 1024),
            (1025, 2048),
        ] {
            assert_eq!(next_pow2(size), surface);
        }
    }
}
