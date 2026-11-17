//! Light colour animations (lanims.xr): named colour key frames that lamps,
//! campfires and anomalies cycle through. The port of
//! `Converter/NoolithData/src/LightAnimations.cpp` (OpenXRay
//! xrEngine/LightAnimLibrary.cpp, `CLAItem` and `ELightAnimLibrary`).

use crate::chunks::ByteReader;
use crate::text::lower;
use std::collections::BTreeMap;

const CHUNK_VERSION: u32 = 0x0000;
const CHUNK_ITEM_LIST: u32 = 0x0001;
const CHUNK_ITEM_COMMON: u32 = 0x0001;
const CHUNK_ITEM_KEYS: u32 = 0x0002;

/// One animation (`CLAItem`): colours keyed by frame.
#[derive(Clone, Debug, PartialEq)]
pub struct LightAnimation {
    pub name: String,
    pub fps: f32,
    pub frame_count: i32,
    /// Frame to 0xAARRGGBB.
    pub keys: BTreeMap<i32, u32>,
}

impl Default for LightAnimation {
    fn default() -> LightAnimation {
        LightAnimation {
            name: String::new(),
            fps: 15.0,
            frame_count: 1,
            keys: BTreeMap::new(),
        }
    }
}

/// `Fcolor::lerp`, then `get()`: per channel, 0..255.
fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let mut out = 0u32;
    for shift in (0..32).step_by(8) {
        let ca = ((a >> shift) & 0xFF) as f32 / 255.0;
        let cb = ((b >> shift) & 0xFF) as f32 / 255.0;
        let mixed = ca + (cb - ca) * t;
        let c = if mixed < 0.0 {
            0.0
        } else if 1.0 < mixed {
            1.0
        } else {
            mixed
        };
        out |= (((c * 255.0).round() as i64 & 0xFF) as u32) << shift;
    }
    out
}

impl LightAnimation {
    /// `CLAItem::InterpolateRGB`.
    pub fn interpolate(&self, frame: i32) -> u32 {
        if self.keys.is_empty() {
            return 0xFFFF_FFFF;
        }
        if let Some(&exact) = self.keys.get(&frame) {
            return exact;
        }
        let next = self.keys.range(frame + 1..).next();
        let previous = self.keys.range(..frame).next_back();
        match (previous, next) {
            (Some((_, &color)), None) | (None, Some((_, &color))) => color,
            (Some((&from, &a)), Some((&to, &b))) => {
                lerp(a, b, (frame - from) as f32 / (to - from) as f32)
            }
            (None, None) => 0xFFFF_FFFF,
        }
    }

    /// `CLAItem::CalculateRGB`: returns the colour at time t (s), looping.
    pub fn calculate(&self, t: f32) -> u32 {
        let length =
            self.frame_count.max(1) as f32 / (if self.fps > 0.0 { self.fps } else { 15.0 });
        let time = if t < 0.0 { 0.0 } else { t };
        let frame = ((time % length) * self.fps).floor() as i32;
        self.interpolate(frame.min(self.frame_count))
    }

    /// Returns the same, as 0..1 red, green, blue and alpha.
    pub fn color(&self, t: f32) -> [f32; 4] {
        let c = self.calculate(t);
        [
            ((c >> 16) & 0xFF) as f32 / 255.0,
            ((c >> 8) & 0xFF) as f32 / 255.0,
            (c & 0xFF) as f32 / 255.0,
            ((c >> 24) & 0xFF) as f32 / 255.0,
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub struct LightAnimationLibrary {
    items: Vec<LightAnimation>,
}

impl LightAnimationLibrary {
    /// Parses lanims.xr. Returns false if it doesn't decode.
    pub fn load(&mut self, data: &[u8]) -> bool {
        match LightAnimationLibrary::read(data) {
            Ok(Some(items)) => {
                self.items = items;
                true
            }
            _ => {
                self.items.clear();
                false
            }
        }
    }

    fn read(data: &[u8]) -> Result<Option<Vec<LightAnimation>>, String> {
        let file = ByteReader::new(data);
        let mut version = 0u16;
        if let Some(mut chunk) = file.chunk(CHUNK_VERSION) {
            version = chunk.u16()?;
        }
        let Some(list) = file.chunk(CHUNK_ITEM_LIST) else {
            return Ok(None);
        };
        let mut items = Vec::new();
        let mut id = 0u32;
        while let Some(item) = list.chunk(id) {
            let mut animation = LightAnimation::default();
            if let Some(mut common) = item.chunk(CHUNK_ITEM_COMMON) {
                animation.name = lower(&common.string_z());
                animation.fps = common.f32()?;
                animation.frame_count = common.u32()? as i32;
            }
            if let Some(mut keys) = item.chunk(CHUNK_ITEM_KEYS) {
                let count = keys.u32()? as usize;
                keys.need_items(count, 8)?;
                for _ in 0..count {
                    let frame = keys.u32()? as i32;
                    let mut color = keys.u32()?;
                    if version == 0 {
                        // `subst_alpha(bgr2rgb(c), alpha(c))`: the old files kept blue in the low
                        // byte.
                        color =
                            (color & 0xFF00_FF00) | ((color >> 16) & 0xFF) | ((color & 0xFF) << 16);
                    }
                    animation.keys.insert(frame, color);
                }
            }
            items.push(animation);
            id += 1;
        }
        Ok(Some(items))
    }

    /// Finds one by name, in any case.
    pub fn find(&self, name: &str) -> Option<&LightAnimation> {
        let name = lower(name);
        self.items.iter().find(|item| item.name == name)
    }

    pub fn items(&self) -> &[LightAnimation] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: u32, data: &[u8]) -> Vec<u8> {
        let mut out = id.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    fn library(version: Option<u16>) -> Vec<u8> {
        let mut common = b"Fire\\Red\0".to_vec();
        common.extend_from_slice(&10.0f32.to_le_bytes());
        common.extend_from_slice(&20u32.to_le_bytes());
        let mut keys = 2u32.to_le_bytes().to_vec();
        for (frame, color) in [(0u32, 0xFF10_2030u32), (10, 0xFF30_4050)] {
            keys.extend_from_slice(&frame.to_le_bytes());
            keys.extend_from_slice(&color.to_le_bytes());
        }
        let item = [
            chunk(CHUNK_ITEM_COMMON, &common),
            chunk(CHUNK_ITEM_KEYS, &keys),
        ]
        .concat();
        let list = chunk(CHUNK_ITEM_LIST, &chunk(0, &item));
        match version {
            Some(v) => [chunk(CHUNK_VERSION, &v.to_le_bytes()), list].concat(),
            None => list,
        }
    }

    #[test]
    fn colours_by_frame() {
        let mut lanims = LightAnimationLibrary::default();
        assert!(lanims.load(&library(Some(1))));
        let fire = lanims.find("FIRE\\red").unwrap();
        assert!(
            fire.fps == 10.0
                && fire.frame_count == 20
                && fire.keys.len() == 2
                && lanims.items().len() == 1
        );
        assert_eq!(fire.interpolate(0), 0xFF10_2030);
        assert_eq!(fire.interpolate(5), 0xFF20_3040); // half way
        assert_eq!(fire.interpolate(15), 0xFF30_4050); // past the last key
        assert_eq!(fire.interpolate(-3), 0xFF10_2030);
        assert_eq!(fire.calculate(0.5), 0xFF20_3040);
        assert_eq!(fire.calculate(2.5), 0xFF20_3040); // loops every 2 s
        assert_eq!(fire.calculate(-1.0), 0xFF10_2030);
        assert_eq!(
            fire.color(0.0),
            [16.0 / 255.0, 32.0 / 255.0, 48.0 / 255.0, 1.0]
        );
        assert_eq!(LightAnimation::default().calculate(1.0), 0xFFFF_FFFF);

        // The old files kept blue in the low byte.
        assert!(lanims.load(&library(None)));
        assert_eq!(lanims.items()[0].interpolate(0), 0xFF30_2010);
        // Not a library, and one cut short.
        assert!(!lanims.load(b"junk") && lanims.items().is_empty());
        let whole = library(Some(1));
        let mut cut = whole[..whole.len() - 4].to_vec();
        // The chunk sizes still say the data is all there.
        cut.extend_from_slice(&[0, 0]);
        assert!(!lanims.load(&cut));
    }
}
