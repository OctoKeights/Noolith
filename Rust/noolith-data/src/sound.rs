//! Game sounds: X-Ray's .ogg files (Ogg Vorbis) decoded to 16-bit PCM, plus the
//! 3D parameters X-Ray keeps in the file's first Vorbis comment
//! (xrSound/SoundRender_Source.cpp): the distance range, the base volume and
//! the game type. The port of `Converter/NoolithData/src/Sound.cpp`.
//!
//! The C++ decodes with stb_vorbis, a third-party C file. This decodes with
//! `rustb-vorbis`, the port of that file to Rust
//! (https://github.com/OctoKeights/rustb-vorbis), which gives the same samples.

use rustb_vorbis::{Pi, Vorbis};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoundParams {
    /// False if the file has no X-Ray comment, and these are the defaults below.
    pub from_file: bool,
    /// Full volume within this distance, in metres.
    pub min_dist: f32,
    /// Silent beyond this distance, in metres.
    pub max_dist: f32,
    pub base_volume: f32,
    pub game_type: u32,
    pub max_ai_dist: f32,
}

impl Default for SoundParams {
    fn default() -> SoundParams {
        SoundParams {
            from_file: false,
            min_dist: 1.0,
            max_dist: 300.0,
            base_volume: 1.0,
            game_type: 0,
            max_ai_dist: 300.0,
        }
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn f32_at(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(u32_at(bytes, at))
}

/// Returns the second packet of the first logical stream: the Vorbis comment
/// header.
fn read_comment_packet(ogg: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    let mut packet_index = 0;
    let mut current: Vec<u8> = Vec::new();
    while pos + 27 <= ogg.len() && &ogg[pos..pos + 4] == b"OggS" {
        let segments = usize::from(ogg[pos + 26]);
        if pos + 27 + segments > ogg.len() {
            return None;
        }
        let lacing = &ogg[pos + 27..pos + 27 + segments];
        let mut data = pos + 27 + segments;
        for &length in lacing {
            let length = usize::from(length);
            if data + length > ogg.len() {
                return None;
            }
            current.extend_from_slice(&ogg[data..data + length]);
            data += length;
            if length < 255 {
                // The end of the packet.
                if packet_index == 1 {
                    return Some(current);
                }
                packet_index += 1;
                current.clear();
            }
        }
        pos = data;
    }
    None
}

/// A whole sound, decoded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DecodedSound {
    pub channels: i32,
    pub sample_rate: i32,
    /// Interleaved.
    pub samples: Vec<i16>,
    pub params: SoundParams,
}

impl DecodedSound {
    pub fn seconds(&self) -> f64 {
        if self.channels != 0 && self.sample_rate != 0 {
            self.samples.len() as f64 / f64::from(self.channels) / f64::from(self.sample_rate)
        } else {
            0.0
        }
    }
}

/// Decodes a whole .ogg file.
pub fn decode_ogg(ogg: &[u8]) -> Result<DecodedSound, String> {
    if ogg.is_empty() || ogg.len() > 0x7FFF_FFFF {
        return Err("empty or too large".to_string());
    }
    // stb_vorbis with its own pi, in C++, as Sound.cpp builds it.
    let mut vorbis = Vorbis::open_with_pi(ogg, Pi::FloatCpp)
        .map_err(|error| format!("not a valid Ogg Vorbis file ({})", error.code()))?;
    let info = vorbis.info();
    let length = vorbis.stream_length_in_samples();
    // The C++ reserves the length the file claims, and a broken file can claim
    // anything.
    let mut samples =
        Vec::with_capacity((length as usize).saturating_mul(info.channels).min(1 << 24));
    let mut buffer = vec![0i16; 4096 * info.channels];
    loop {
        let frames = vorbis.get_samples_short_interleaved(info.channels, &mut buffer);
        if frames == 0 {
            break;
        }
        samples.extend_from_slice(&buffer[..frames * info.channels]);
    }
    if samples.is_empty() {
        return Err("no audio".to_string());
    }
    Ok(DecodedSound {
        channels: info.channels as i32,
        sample_rate: info.sample_rate as i32,
        samples,
        params: read_ogg_params(ogg),
    })
}

/// Reads the X-Ray parameters from an .ogg file's comment header.
pub fn read_ogg_params(ogg: &[u8]) -> SoundParams {
    let mut params = SoundParams::default();
    let Some(p) = read_comment_packet(ogg) else {
        return params;
    };
    if p.len() < 7 + 4 || p[0] != 3 || &p[1..7] != b"vorbis" {
        return params;
    }
    let mut at = 7usize;
    let vendor = u32_at(&p, at) as usize;
    at = at.saturating_add(4).saturating_add(vendor);
    if at.saturating_add(8) > p.len() || u32_at(&p, at) == 0 {
        return params;
    }
    at += 4;
    let length = u32_at(&p, at) as usize;
    at += 4;
    if at.saturating_add(length) > p.len() || length < 4 {
        return params;
    }
    let c = &p[at..at + length];
    let version = u32_at(c, 0);
    if version == 1 && length >= 16 {
        params.min_dist = f32_at(c, 4);
        params.max_dist = f32_at(c, 8);
        params.game_type = u32_at(c, 12);
        params.max_ai_dist = params.max_dist;
        params.from_file = true;
    } else if version == 2 && length >= 20 {
        params.min_dist = f32_at(c, 4);
        params.max_dist = f32_at(c, 8);
        params.base_volume = f32_at(c, 12);
        params.game_type = u32_at(c, 16);
        params.max_ai_dist = params.max_dist;
        params.from_file = true;
    } else if version >= 3 && length >= 24 {
        params.min_dist = f32_at(c, 4);
        params.max_dist = f32_at(c, 8);
        params.base_volume = f32_at(c, 12);
        params.game_type = u32_at(c, 16);
        params.max_ai_dist = f32_at(c, 20);
        params.from_file = true;
    }
    if params.min_dist.is_nan()
        || params.min_dist <= 0.0
        || params.max_dist.is_nan()
        || params.max_dist <= params.min_dist
    {
        params.min_dist = 1.0;
        params.max_dist = 300.0;
    }
    if params.base_volume.is_nan() || params.base_volume <= 0.0 {
        params.base_volume = 1.0;
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes one Ogg page holding whole packets.
    fn page(packets: &[&[u8]]) -> Vec<u8> {
        let mut lacing = Vec::new();
        for packet in packets {
            let mut left = packet.len();
            while left >= 255 {
                lacing.push(255u8);
                left -= 255;
            }
            lacing.push(left as u8);
        }
        let mut out = b"OggS".to_vec();
        out.extend_from_slice(&[0u8; 22]);
        out.push(lacing.len() as u8);
        out.extend_from_slice(&lacing);
        for packet in packets {
            out.extend_from_slice(packet);
        }
        out
    }

    fn comment_packet(comment: &[u8]) -> Vec<u8> {
        let mut out = b"\x03vorbis".to_vec();
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(b"Xiph");
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&(comment.len() as u32).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    fn xray_comment(version: u32, values: &[f32], game_type: u32, ai: Option<f32>) -> Vec<u8> {
        let mut out = version.to_le_bytes().to_vec();
        for value in values {
            out.extend_from_slice(&value.to_le_bytes());
        }
        out.extend_from_slice(&game_type.to_le_bytes());
        if let Some(distance) = ai {
            out.extend_from_slice(&distance.to_le_bytes());
        }
        out
    }

    #[test]
    fn xray_comments() {
        let identification = [1u8; 30];
        let file = |comment: &[u8]| {
            [
                page(&[&identification]),
                page(&[&comment_packet(comment), &[5u8; 300]]),
            ]
            .concat()
        };

        let v3 = read_ogg_params(&file(&xray_comment(
            3,
            &[2.0, 50.0, 0.8],
            0x0800_0000,
            Some(120.0),
        )));
        assert_eq!(
            v3,
            SoundParams {
                from_file: true,
                min_dist: 2.0,
                max_dist: 50.0,
                base_volume: 0.8,
                game_type: 0x0800_0000,
                max_ai_dist: 120.0
            }
        );
        let v2 = read_ogg_params(&file(&xray_comment(2, &[2.0, 50.0, 0.5], 7, None)));
        assert!(
            v2.from_file && v2.base_volume == 0.5 && v2.game_type == 7 && v2.max_ai_dist == 50.0
        );
        let v1 = read_ogg_params(&file(&xray_comment(1, &[3.0, 40.0], 9, None)));
        assert!(
            v1.from_file
                && v1.min_dist == 3.0
                && v1.base_volume == 1.0
                && v1.game_type == 9
                && v1.max_ai_dist == 40.0
        );
        // A range that makes no sense, and no volume, fall back to the defaults.
        let odd = read_ogg_params(&file(&xray_comment(3, &[5.0, 5.0, 0.0], 1, Some(10.0))));
        assert!(
            odd.from_file
                && odd.min_dist == 1.0
                && odd.max_dist == 300.0
                && odd.base_volume == 1.0
                && odd.max_ai_dist == 10.0
        );

        // No X-Ray comment, not a comment header, not an Ogg file, and a file cut
        // short.
        assert_eq!(read_ogg_params(&file(b"ab")), SoundParams::default());
        assert_eq!(
            read_ogg_params(&[page(&[&identification]), page(&[b"\x05vorbis junk here"])].concat()),
            SoundParams::default()
        );
        assert_eq!(read_ogg_params(b"RIFF...."), SoundParams::default());
        let whole = file(&xray_comment(3, &[2.0, 50.0, 0.8], 1, Some(120.0)));
        assert_eq!(
            read_ogg_params(&whole[..whole.len() - 310]),
            SoundParams::default()
        );
        // A comment packet that spans two pages.
        let long = comment_packet(
            &[
                xray_comment(3, &[2.0, 50.0, 0.8], 1, Some(120.0)),
                vec![0u8; 400],
            ]
            .concat(),
        );
        let mut first = b"OggS".to_vec();
        first.extend_from_slice(&[0u8; 22]);
        first.extend_from_slice(&[1, 255]);
        first.extend_from_slice(&long[..255]);
        let spanning = [page(&[&identification]), first, page(&[&long[255..]])].concat();
        assert!(read_ogg_params(&spanning).from_file);
    }

    #[test]
    fn decoding() {
        // A hundredth of a second of a made-up chirp. ffmpeg made the file (see
        // rustb-vorbis's tests/data/README.md, mono_tiny.ogg).
        let chirp = include_bytes!("../tests/data/chirp.ogg");
        let sound = decode_ogg(chirp).unwrap();
        assert_eq!(
            (sound.channels, sound.sample_rate, sound.samples.len()),
            (1, 44100, 441)
        );
        assert_eq!(sound.seconds(), 0.01);
        assert_eq!(sound.params, read_ogg_params(chirp));
        assert!(sound.samples.iter().any(|&sample| sample.abs() > 1000));

        assert_eq!(decode_ogg(&[]).err().as_deref(), Some("empty or too large"));
        assert_eq!(
            decode_ogg(b"RIFF....WAVE").err().as_deref(),
            Some("not a valid Ogg Vorbis file (30)")
        );
        // Its headers alone: a sound with nothing in it.
        let mut vorbis = Vorbis::open(chirp).unwrap();
        vorbis.seek_start().unwrap();
        let headers = &chirp[..vorbis.file_offset() as usize - 30];
        assert!(decode_ogg(headers).is_err());
        assert_eq!(DecodedSound::default().seconds(), 0.0);
    }
}
