//! The artefact detectors. The port of
//! `Converter/NoolithData/src/Game/Detector.cpp` (OpenXRay xrGame:
//! `CCustomDetector` with its `CAfList`, `CSimpleDetector`, `CAdvancedDetector`
//! and `CEliteDetector`, and `CArtefact`'s `SArtefactDetectorsSupport`).
//!
//! It has what a detector in the hand makes of the artefacts around it. It
//! beeps faster the nearer the nearest one lies, flashes (the simple one),
//! points at it (the advanced one) or shows them all on its screen (the elite
//! and scientific ones), and an artefact that hides shows itself while a
//! detector is within its visibility radius. The host gives the artefacts lying
//! about, and plays the beeps, the lamp, the arrow and the screen's dots.

use crate::cpp::{clamp_f32, f32_to_i32, max_f32};
use crate::ini::{Ini, get_item, item_count};
use crate::text::atof;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DetectorKind {
    /// `DET_SIMP`: a beep and a lamp.
    #[default]
    Simple,
    /// `DET_ADVA`: an arrow towards the nearest artefact.
    Advanced,
    /// `DET_ELIT`: a screen with every artefact around.
    Elite,
    /// `DET_SCIE`: the elite's screen, with anomalies on it.
    Scientific,
}

/// How a detector sounds for one kind of artefact.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtefactType {
    /// The seconds between beeps right at the artefact (`af_freq_N`'s first).
    pub period_near: f32,
    /// ... and at the edge of its radius.
    pub period_far: f32,
    /// `af_radius_N`, or else the detector's `af_radius`.
    pub radius: f32,
    /// `af_sound_N_`.
    pub sound: String,
}

impl Default for ArtefactType {
    fn default() -> Self {
        ArtefactType {
            period_near: 0.05,
            period_far: 2.0,
            radius: 30.0,
            sound: String::new(),
        }
    }
}

/// A detector section's settings (`CCustomDetector::Load`,
/// `CDetectList::load`).
#[derive(Clone, Debug, PartialEq)]
pub struct DetectorParams {
    pub kind: DetectorKind,
    /// The artefacts it finds: those of its rank and below (`af_rank`).
    pub rank: i32,
    /// `af_radius`: how far it feels artefacts.
    pub radius: f32,
    /// `af_vis_radius`: hidden artefacts this near show themselves.
    pub vis_radius: f32,
    /// By artefact section.
    pub types: BTreeMap<String, ArtefactType>,
}

impl Default for DetectorParams {
    fn default() -> Self {
        DetectorParams {
            kind: DetectorKind::Simple,
            rank: 1,
            radius: 30.0,
            vis_radius: 3.0,
            types: BTreeMap::new(),
        }
    }
}

fn detector_float(ini: &Ini, section: &str, line: &str, fallback: f32) -> f32 {
    ini.read_string(section, line)
        .map_or(fallback, |text| atof(text) as f32)
}

impl DetectorParams {
    /// Reads a detector section. Returns `None` if the section isn't a detector (by
    /// its class).
    pub fn load(system: &Ini, section: &str) -> Option<DetectorParams> {
        // The classes' own ranks (the `CSimpleDetector`, `CAdvancedDetector` and
        // `CEliteDetector` constructors).
        let (kind, rank) = match system.read_string(section, "class")? {
            "DET_SIMP" => (DetectorKind::Simple, 1),
            "DET_ADVA" => (DetectorKind::Advanced, 2),
            "DET_ELIT" => (DetectorKind::Elite, 3),
            "DET_SCIE" => (DetectorKind::Scientific, 3),
            _ => return None,
        };
        let mut out = DetectorParams {
            kind,
            rank,
            ..DetectorParams::default()
        };
        out.radius = detector_float(system, section, "af_radius", 30.0);
        out.vis_radius = detector_float(system, section, "af_vis_radius", 3.0);
        // `CDetectList::load`: `af_class_1`, `af_class_2`, ... until one is missing.
        for i in 1.. {
            let Some(artefact) = system.read_string(section, &format!("af_class_{i}")) else {
                break;
            };
            if !system.section_exist(artefact) {
                continue;
            }
            let mut kind = ArtefactType {
                radius: out.radius,
                ..ArtefactType::default()
            };
            // `af_min_freq` and `af_max_freq` in Hz (the oldest form), or else `af_freq` as
            // the two periods.
            let line = format!("af_min_freq_{i}");
            if system.line_exist(section, &line) {
                kind.period_far = 1.0 / max_f32(detector_float(system, section, &line, 1.0), 1e-3);
            }
            let line = format!("af_max_freq_{i}");
            if system.line_exist(section, &line) {
                kind.period_near = 1.0 / max_f32(detector_float(system, section, &line, 1.0), 1e-3);
            }
            if let Some(freq) = system.read_string(section, &format!("af_freq_{i}")) {
                kind.period_near = atof(&get_item(freq, 0, ',')) as f32;
                if item_count(freq, ',') > 1 {
                    kind.period_far = atof(&get_item(freq, 1, ',')) as f32;
                }
            }
            if let Some(sound) = system.read_string(section, &format!("af_sound_{i}_")) {
                kind.sound = get_item(sound, 0, ',');
            }
            kind.radius = detector_float(system, section, &format!("af_radius_{i}"), kind.radius);
            out.types.insert(artefact.to_string(), kind);
        }
        Some(out)
    }
}

/// An artefact lying on the level, as the detector needs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetectedArtefact {
    pub id: u16,
    pub section: String,
    pub position: [f32; 3],
    /// `af_rank`.
    pub rank: i32,
    /// `can_be_controlled`: unseen until a detector comes near.
    pub can_hide: bool,
}

/// Reads `af_rank` and `can_be_controlled` of an artefact's section.
pub fn read_artefact_detection(system: &Ini, section: &str, out: &mut DetectedArtefact) {
    out.section = section.to_string();
    out.rank = f32_to_i32(detector_float(system, section, "af_rank", 0.0));
    out.can_hide = system
        .read_string(section, "can_be_controlled")
        .is_some_and(Ini::is_bool);
}

/// `SArtefactDetectorsSupport`'s visibility of one hiding artefact: shown by a
/// detector nearby, it hides again five seconds after the last time one saw it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArtefactVisibility {
    pub visible: bool,
    pub since_seen: f32,
}

impl ArtefactVisibility {
    /// A detector is within reach this frame. Returns true if the artefact has just
    /// shown itself.
    pub fn show(&mut self) -> bool {
        self.since_seen = 0.0;
        if self.visible {
            return false;
        }
        self.visible = true;
        true
    }

    /// A frame passes. Returns true if it has just hidden again (a ranked artefact,
    /// five seconds unseen).
    pub fn update(&mut self, dt: f32, rank: i32) -> bool {
        self.since_seen += dt;
        if self.visible && rank != 0 && self.since_seen > 5.0 {
            self.visible = false;
            return true;
        }
        false
    }
}

/// An artefact on the elite and scientific detectors' screens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetectorDot {
    pub id: u16,
    pub section: String,
    pub position: [f32; 3],
}

/// What a frame of the working detector gives the host.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectorFrame {
    /// Hiding artefacts within the visibility radius
    /// (`CArtefact::SwitchVisibility(true)`).
    pub seen: Vec<u16>,
    pub has_nearest: bool,
    pub nearest: u16,
    /// The distance to the nearest over its radius, from 0 (on it) to 1.
    pub signal: f32,
    /// True to play `beep_sound` now, at `beep_frequency`.
    pub beep: bool,
    pub beep_sound: String,
    pub beep_frequency: f32,
    /// The simple detector's lamp lights for this long (with a beep).
    pub flash_seconds: f32,
    /// The advanced detector's arrow, from the camera to the nearest.
    pub has_direction: bool,
    pub direction: [f32; 3],
    /// The elite and scientific detectors' screens.
    pub dots: Vec<DetectorDot>,
}

impl Default for DetectorFrame {
    fn default() -> Self {
        DetectorFrame {
            seen: Vec::new(),
            has_nearest: false,
            nearest: 0,
            signal: 0.0,
            beep: false,
            beep_sound: String::new(),
            beep_frequency: 1.0,
            flash_seconds: 0.0,
            has_direction: false,
            direction: [0.0; 3],
            dots: Vec::new(),
        }
    }
}

/// The beeps' clock for one artefact.
#[derive(Clone, Copy, Debug, Default)]
struct Info {
    sound_time: f32,
    period: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Detector {
    pub params: DetectorParams,
    infos: BTreeMap<u16, Info>,
}

impl Detector {
    pub fn new(params: DetectorParams) -> Detector {
        Detector {
            params,
            infos: BTreeMap::new(),
        }
    }

    /// The detector is put away, and the beeps' clocks start over.
    pub fn reset(&mut self) {
        self.infos.clear();
    }

    /// `CCustomDetector::UpfateWork` with `Scan`: the artefacts within the
    /// detector's radius that it can find (not carried: the host leaves those out),
    /// by the detector's and the camera's places.
    pub fn update(
        &mut self,
        dt: f32,
        detector_position: &[f32; 3],
        camera_position: &[f32; 3],
        around: &[DetectedArtefact],
    ) -> DetectorFrame {
        let mut frame = DetectorFrame::default();
        let distance = |a: &DetectedArtefact| {
            let (dx, dy, dz) = (
                a.position[0] - detector_position[0],
                a.position[1] - detector_position[1],
                a.position[2] - detector_position[2],
            );
            (dx * dx + dy * dy + dz * dz).sqrt()
        };
        let screen = matches!(
            self.params.kind,
            DetectorKind::Elite | DetectorKind::Scientific
        );
        // `CAfList::feel_touch_contact`: within the radius, of a kind the detector
        // knows, and of its rank or below.
        let mut nearest: Option<(&DetectedArtefact, &ArtefactType)> = None;
        let mut nearest_distance = f32::MAX;
        let mut kept: BTreeMap<u16, Info> = BTreeMap::new();
        for a in around {
            let Some(kind) = self.params.types.get(&a.section) else {
                continue;
            };
            let d = distance(a);
            // Not `d <= radius`: a distance that is not a number is within any radius.
            if a.rank > self.params.rank || d > self.params.radius {
                continue;
            }
            kept.insert(a.id, self.infos.get(&a.id).copied().unwrap_or_default());
            if a.can_hide && d < self.params.vis_radius {
                frame.seen.push(a.id);
            }
            if d < nearest_distance {
                nearest_distance = d;
                nearest = Some((a, kind));
            }
            if screen {
                frame.dots.push(DetectorDot {
                    id: a.id,
                    section: a.section.clone(),
                    position: a.position,
                });
            }
        }
        self.infos = kept;
        // The elite's `Scan` only fills its screen, and the others sound for the
        // nearest artefact (`CAfList::scan`).
        let Some((nearest, nearest_type)) = nearest.filter(|_| !screen) else {
            return frame;
        };

        frame.has_nearest = true;
        frame.nearest = nearest.id;
        frame.signal = clamp_f32(
            if nearest_type.radius > 0.0 {
                nearest_distance / nearest_type.radius
            } else {
                0.0
            },
            0.0,
            1.0,
        );
        // `CDetectList::update_sound`: the period between beeps grows with the square
        // of the distance.
        let info = self.infos.entry(nearest.id).or_default();
        info.period = nearest_type.period_near
            + (nearest_type.period_far - nearest_type.period_near) * (frame.signal * frame.signal);
        if info.sound_time > info.period {
            info.sound_time = 0.0;
            frame.beep = !nearest_type.sound.is_empty();
            frame.beep_sound = nearest_type.sound.clone();
            frame.beep_frequency = 0.9 + (1.4 - 0.9) * (1.0 - frame.signal);
            // `CSimpleDetector::Scan`: its lamp flashes with the beep, for the signal's
            // part of a second.
            if self.params.kind == DetectorKind::Simple {
                frame.flash_seconds = frame.signal;
            }
        } else {
            info.sound_time += dt;
        }

        if self.params.kind == DetectorKind::Advanced {
            // `CAdvancedDetector::Scan`: from the camera to the artefact.
            let dir = [
                nearest.position[0] - camera_position[0],
                nearest.position[1] - camera_position[1],
                nearest.position[2] - camera_position[2],
            ];
            let length = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
            if length > 1e-5 {
                frame.has_direction = true;
                frame.direction = [dir[0] / length, dir[1] / length, dir[2] / length];
            }
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ini::NoFiles;

    /// The C++ tests' `TestDetector`.
    #[test]
    fn detector() {
        let system = Ini::parse(
            "[af_a]\naf_rank = 1\ncan_be_controlled = true\n[af_b]\naf_rank = 2\n[medkit]\nclass = II_MEDKI\n\
             [det_simple]\nclass = DET_SIMP\naf_radius = 30\naf_vis_radius = 3\naf_class_1 = af_a\naf_sound_1_ = detectors\\art_beep1\naf_freq_1 = 0.05, 2\n\
             af_class_2 = af_b\naf_sound_2_ = detectors\\art_beep1\naf_freq_2 = 0.05, 2\n\
             [det_adv]:det_simple\nclass = DET_ADVA\naf_vis_radius = 4\n[det_elite]:det_simple\nclass = DET_ELIT\n",
            "",
            &NoFiles,
        );
        // The simple one's artefact kinds, beep periods and sound.
        let simple = DetectorParams::load(&system, "det_simple").unwrap();
        assert!(simple.kind == DetectorKind::Simple && simple.rank == 1 && simple.types.len() == 2);
        assert_eq!(
            simple.types["af_a"],
            ArtefactType {
                period_near: 0.05,
                period_far: 2.0,
                radius: 30.0,
                sound: "detectors\\art_beep1".to_string()
            }
        );
        // The classes' ranks, and another item isn't one.
        let advanced = DetectorParams::load(&system, "det_adv").unwrap();
        let elite = DetectorParams::load(&system, "det_elite").unwrap();
        assert!(
            advanced.rank == 2
                && advanced.vis_radius == 4.0
                && elite.rank == 3
                && DetectorParams::load(&system, "medkit").is_none()
                && DetectorParams::load(&system, "none").is_none()
        );

        // An artefact's rank and whether it hides.
        let mut a = DetectedArtefact {
            id: 1,
            ..DetectedArtefact::default()
        };
        let mut b = DetectedArtefact {
            id: 2,
            ..DetectedArtefact::default()
        };
        read_artefact_detection(&system, "af_a", &mut a);
        read_artefact_detection(&system, "af_b", &mut b);
        assert!(a.rank == 1 && a.can_hide && b.rank == 2 && !b.can_hide);
        a.position[0] = 15.0;
        b.position[0] = 5.0;
        let at = [0.0f32; 3];

        // The simple one doesn't find a rank 2 artefact, and the signal is the distance
        // over the radius.
        let mut det = Detector {
            params: simple,
            ..Detector::default()
        };
        let f = det.update(0.1, &at, &at, &[a.clone(), b.clone()]);
        assert!(
            f.has_nearest
                && f.nearest == 1
                && (f.signal - 0.5).abs() < 1e-5
                && !f.beep
                && f.seen.is_empty()
                && f.dots.is_empty()
        );
        // Beeps by the distance, with the lamp and the pitch. The period at half the
        // radius is 0.05 + 1.95 * 0.25 = 0.5375 s, so a beep every 7 frames of 0.1 s.
        let (mut beeps, mut flash, mut frequency) = (0, 0.0f32, 0.0f32);
        for _ in 0..100 {
            let f = det.update(0.1, &at, &at, &[a.clone(), b.clone()]);
            if f.beep {
                beeps += 1;
                flash = f.flash_seconds;
                frequency = f.beep_frequency;
            }
        }
        assert!(beeps == 14 && (flash - 0.5).abs() < 1e-5 && (frequency - 1.15).abs() < 1e-5);
        // A hiding artefact within the visibility radius is seen.
        a.position[0] = 2.0;
        assert_eq!(det.update(0.1, &at, &at, &[a.clone(), b.clone()]).seen, [1]);

        // The advanced one points from the camera to the nearest artefact.
        det.params = advanced;
        det.reset();
        let camera = [0.0f32, 0.0, -5.0];
        b.position[0] = 0.0;
        b.position[2] = 5.0;
        a.position[0] = 20.0;
        let f = det.update(0.1, &at, &camera, &[a.clone(), b.clone()]);
        assert!(
            f.has_nearest
                && f.nearest == 2
                && f.has_direction
                && (f.direction[2] - 1.0).abs() < 1e-5
                && f.flash_seconds == 0.0
        );

        // The elite one shows every artefact around on its screen, within its radius.
        det.params = elite;
        let f = det.update(0.1, &at, &camera, &[a.clone(), b.clone()]);
        assert!(f.dots.len() == 2 && !f.beep && !f.has_direction);
        a.position[0] = 40.0;
        let f = det.update(0.1, &at, &camera, &[a.clone(), b.clone()]);
        assert!(f.dots.len() == 1 && f.dots[0].id == 2);

        // An artefact shown hides again five seconds after it was last seen, unless it
        // has no rank.
        let mut seen = ArtefactVisibility::default();
        assert!(
            seen.show()
                && !seen.show()
                && seen.visible
                && !seen.update(4.0, 1)
                && seen.update(1.5, 1)
                && !seen.visible
        );
        assert!(seen.show() && !seen.update(10.0, 0) && seen.visible);
    }
}
