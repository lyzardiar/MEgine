//! Savable multi-track Timeline asset (`METMLN01` binary + RON authoring format).

use crate::anim2d::GenericProperty;
use crate::clip::CurveInterpMode;
use me_base::{Quat, Vec3};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize, rancor::Error as RkyvError};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const TIMELINE_ASSET_VERSION: u32 = 1;
pub const TIMELINE_BIN_MAGIC: &[u8; 8] = b"METMLN01";
const MAX_TIMELINE_TRACKS: usize = 256;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub enum TimelineWrapMode {
    #[default]
    Once,
    Loop,
    Hold,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub enum TimelineBinding {
    #[default]
    SelfRoot,
    RelativePath(String),
    Slot(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineTransformKey {
    pub time: f32,
    pub value: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineQuatKey {
    pub time: f32,
    pub value: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelinePropertyKey {
    pub time: f32,
    pub values: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineActivationClip {
    pub start: f32,
    pub end: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineAudioClip {
    pub start: f32,
    pub duration: f32,
    pub asset_path: String,
    pub volume: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineAnimClip {
    pub start: f32,
    pub duration: f32,
    pub clip_name: String,
    pub speed: f32,
    pub looping: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineEventMarker {
    pub time: f32,
    pub name: String,
    pub payload: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineCameraClip {
    pub start: f32,
    pub end: f32,
    pub fov_degrees: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub enum TimelineTrackKind {
    Transform {
        mode: CurveInterpMode,
        translation: Vec<TimelineTransformKey>,
        rotation: Vec<TimelineQuatKey>,
        scale: Vec<TimelineTransformKey>,
    },
    Property {
        property: GenericProperty,
        mode: CurveInterpMode,
        keys: Vec<TimelinePropertyKey>,
    },
    Activation {
        clips: Vec<TimelineActivationClip>,
    },
    AnimationClip {
        clips: Vec<TimelineAnimClip>,
    },
    Audio {
        clips: Vec<TimelineAudioClip>,
    },
    Event {
        markers: Vec<TimelineEventMarker>,
    },
    Camera {
        clips: Vec<TimelineCameraClip>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineTrack {
    pub id: u32,
    pub name: String,
    pub binding: TimelineBinding,
    pub muted: bool,
    pub kind: TimelineTrackKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvDeserialize, RkyvSerialize)]
pub struct TimelineAsset {
    pub version: u32,
    pub name: String,
    pub duration: f32,
    pub fps: f32,
    pub wrap_mode: TimelineWrapMode,
    pub tracks: Vec<TimelineTrack>,
}

impl Default for TimelineAsset {
    fn default() -> Self {
        Self {
            version: TIMELINE_ASSET_VERSION,
            name: "Timeline".into(),
            duration: 0.0,
            fps: 60.0,
            wrap_mode: TimelineWrapMode::Once,
            tracks: Vec::new(),
        }
    }
}

impl TimelineAsset {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != TIMELINE_ASSET_VERSION {
            return Err(format!("unsupported timeline version {}", self.version));
        }
        if !self.duration.is_finite() || self.duration < 0.0 {
            return Err("timeline duration must be finite and >= 0".into());
        }
        if !self.fps.is_finite() || !(1.0..=240.0).contains(&self.fps) {
            return Err(format!("timeline fps {} outside 1..=240", self.fps));
        }
        if self.tracks.len() > MAX_TIMELINE_TRACKS {
            return Err(format!("timeline has {} tracks (max {MAX_TIMELINE_TRACKS})", self.tracks.len()));
        }
        let mut ids = HashSet::with_capacity(self.tracks.len());
        for track in &self.tracks {
            if !ids.insert(track.id) {
                return Err(format!("duplicate timeline track id {}", track.id));
            }
            validate_track_kind(&track.kind, track.id)?;
        }
        Ok(())
    }

    pub fn effective_duration(&self) -> f32 {
        let mut max_t = if self.duration.is_finite() && self.duration > 0.0 { self.duration } else { 0.0 };
        for track in &self.tracks {
            let end = match &track.kind {
                TimelineTrackKind::Transform { translation, rotation, scale, .. } => {
                    let t = translation.last().map_or(0.0, |k| k.time);
                    let r = rotation.last().map_or(0.0, |k| k.time);
                    let s = scale.last().map_or(0.0, |k| k.time);
                    t.max(r).max(s)
                }
                TimelineTrackKind::Property { keys, .. } => keys.last().map_or(0.0, |k| k.time),
                TimelineTrackKind::Activation { clips } => clips.iter().map(|c| c.end).fold(0.0_f32, f32::max),
                TimelineTrackKind::AnimationClip { clips } => clips.iter().map(|c| c.start + c.duration).fold(0.0_f32, f32::max),
                TimelineTrackKind::Audio { clips } => clips.iter().map(|c| c.start + c.duration).fold(0.0_f32, f32::max),
                TimelineTrackKind::Event { markers } => markers.last().map_or(0.0, |m| m.time),
                TimelineTrackKind::Camera { clips } => clips.iter().map(|c| c.end).fold(0.0_f32, f32::max),
            };
            if end.is_finite() && end > max_t {
                max_t = end;
            }
        }
        max_t
    }

    /// Wraps or clamps `t` according to `wrap`, returning `(time, finished)`.
    pub fn wrap_time(&self, t: f32, wrap: TimelineWrapMode) -> (f32, bool) {
        let dur = self.effective_duration();
        if !t.is_finite() || dur <= 1e-6 {
            return (0.0, true);
        }
        match wrap {
            TimelineWrapMode::Once => {
                if t >= dur { (dur, true) } else { (t.max(0.0), false) }
            }
            TimelineWrapMode::Hold => (t.clamp(0.0, dur), false),
            TimelineWrapMode::Loop => (t.rem_euclid(dur), false),
        }
    }

    pub fn sample_transform(
        mode: CurveInterpMode,
        translation: &[TimelineTransformKey],
        rotation: &[TimelineQuatKey],
        scale: &[TimelineTransformKey],
        time: f32,
    ) -> (Option<Vec3>, Option<Quat>, Option<Vec3>) {
        let t = sample_vec3(mode, translation, time);
        let r = sample_quat(mode, rotation, time);
        let s = sample_vec3(mode, scale, time);
        (t, r, s)
    }

    pub fn sample_property(mode: CurveInterpMode, keys: &[TimelinePropertyKey], time: f32) -> Option<[f32; 3]> {
        let first = keys.first()?;
        let last = keys.last()?;
        if !time.is_finite() || time <= first.time {
            return Some(first.values);
        }
        if time >= last.time {
            return Some(last.values);
        }
        let idx = keys.partition_point(|k| k.time <= time).saturating_sub(1);
        let k0 = keys[idx];
        if mode == CurveInterpMode::Stepped || time == k0.time {
            return Some(k0.values);
        }
        let k1 = keys[idx + 1];
        let a = mode.remap_alpha((time - k0.time) / (k1.time - k0.time).max(1e-6));
        Some([
            k0.values[0] + (k1.values[0] - k0.values[0]) * a,
            k0.values[1] + (k1.values[1] - k0.values[1]) * a,
            k0.values[2] + (k1.values[2] - k0.values[2]) * a,
        ])
    }

    pub fn is_active_at(clips: &[TimelineActivationClip], time: f32) -> bool {
        clips.iter().any(|c| time >= c.start && time < c.end)
    }

    pub fn active_camera_at(clips: &[TimelineCameraClip], time: f32) -> Option<&TimelineCameraClip> {
        clips.iter().find(|c| time >= c.start && time < c.end)
    }

    /// Collects unmuted event markers fired between `prev_time` and `curr_time`.
    /// When `wrapped` is true, covers `(prev_time, duration]` followed by `[0.0, curr_time]`.
    pub fn collect_events_in_window(&self, prev_time: f32, curr_time: f32, wrapped: bool) -> Vec<(u32, &TimelineEventMarker)> {
        let dur = self.effective_duration();
        let mut out = Vec::new();
        for track in &self.tracks {
            if track.muted {
                continue;
            }
            if let TimelineTrackKind::Event { markers } = &track.kind {
                for m in markers {
                    let hit = if wrapped {
                        (m.time > prev_time && m.time <= dur) || (m.time >= 0.0 && m.time <= curr_time)
                    } else {
                        m.time > prev_time && m.time <= curr_time
                    };
                    if hit {
                        out.push((track.id, m));
                    }
                }
            }
        }
        out
    }

    #[cfg(feature = "ron-format")]
    pub fn to_ron(&self) -> Result<String, String> {
        self.validate()?;
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).map_err(|e| format!("timeline RON encode failed: {e}"))
    }

    #[cfg(feature = "ron-format")]
    pub fn from_ron(source: &str) -> Result<Self, String> {
        let asset: Self = ron::from_str(source).map_err(|e| format!("timeline RON decode failed: {e}"))?;
        asset.validate()?;
        Ok(asset)
    }

    pub fn encode_bin(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let payload = rkyv::to_bytes::<RkyvError>(self).map_err(|e| format!("timeline binary encode failed: {e}"))?;
        let mut out = Vec::with_capacity(TIMELINE_BIN_MAGIC.len() + payload.len());
        out.extend_from_slice(TIMELINE_BIN_MAGIC);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if let Some(payload) = bytes.strip_prefix(TIMELINE_BIN_MAGIC) {
            let mut aligned = rkyv::util::AlignedVec::<16>::new();
            let slice = if payload.as_ptr().align_offset(16) == 0 {
                payload
            } else {
                aligned.extend_from_slice(payload);
                aligned.as_slice()
            };
            let asset = rkyv::from_bytes::<Self, RkyvError>(slice).map_err(|e| format!("timeline binary decode failed: {e}"))?;
            asset.validate()?;
            return Ok(asset);
        }
        #[cfg(feature = "ron-format")]
        {
            let text = std::str::from_utf8(bytes).map_err(|e| format!("invalid timeline UTF-8: {e}"))?;
            Self::from_ron(text)
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err("RON format support is disabled; expected METMLN01 binary timeline".into())
        }
    }
}

fn validate_sorted_times<T>(items: &[T], time_of: impl Fn(&T) -> f32, valid: impl Fn(&T) -> bool, label: &str, id: u32) -> Result<(), String> {
    let mut prev = -1.0_f32;
    for (i, item) in items.iter().enumerate() {
        let t = time_of(item);
        if !t.is_finite() || t < 0.0 || (i > 0 && t < prev) || !valid(item) {
            return Err(format!("track {id}: invalid {label} key #{i}"));
        }
        prev = t;
    }
    Ok(())
}

fn validate_track_kind(kind: &TimelineTrackKind, id: u32) -> Result<(), String> {
    match kind {
        TimelineTrackKind::Transform { translation, rotation, scale, .. } => {
            validate_sorted_times(translation, |k| k.time, |k| k.value.iter().all(|v| v.is_finite()), "translation", id)?;
            validate_sorted_times(rotation, |k| k.time, |k| {
                k.value.iter().all(|v| v.is_finite()) && Quat::from_array(k.value).length_squared() > 1e-8
            }, "rotation", id)?;
            validate_sorted_times(scale, |k| k.time, |k| k.value.iter().all(|v| v.is_finite()), "scale", id)
        }
        TimelineTrackKind::Property { keys, .. } => {
            validate_sorted_times(keys, |k| k.time, |k| k.values.iter().all(|v| v.is_finite()), "property", id)
        }
        TimelineTrackKind::Activation { clips } => {
            for (i, c) in clips.iter().enumerate() {
                if !c.start.is_finite() || !c.end.is_finite() || c.start < 0.0 || c.end < c.start {
                    return Err(format!("track {id}: invalid activation clip #{i}"));
                }
            }
            Ok(())
        }
        TimelineTrackKind::AnimationClip { clips } => {
            for (i, c) in clips.iter().enumerate() {
                if !c.start.is_finite() || !c.duration.is_finite() || c.start < 0.0 || c.duration < 0.0 || !c.speed.is_finite() {
                    return Err(format!("track {id}: invalid animation clip #{i}"));
                }
            }
            Ok(())
        }
        TimelineTrackKind::Audio { clips } => {
            for (i, c) in clips.iter().enumerate() {
                if !c.start.is_finite() || !c.duration.is_finite() || c.start < 0.0 || c.duration < 0.0 || !c.volume.is_finite() || c.volume < 0.0 || !c.pitch.is_finite() || c.pitch <= 0.0 {
                    return Err(format!("track {id}: invalid audio clip #{i}"));
                }
            }
            Ok(())
        }
        TimelineTrackKind::Event { markers } => {
            validate_sorted_times(markers, |m| m.time, |m| !m.name.trim().is_empty(), "event", id)
        }
        TimelineTrackKind::Camera { clips } => {
            for (i, c) in clips.iter().enumerate() {
                let fov_ok = c.fov_degrees.is_none_or(|f| f.is_finite() && (1.0..=179.0).contains(&f));
                if !c.start.is_finite() || !c.end.is_finite() || c.start < 0.0 || c.end < c.start || !fov_ok {
                    return Err(format!("track {id}: invalid camera clip #{i}"));
                }
            }
            Ok(())
        }
    }
}

fn sample_vec3(mode: CurveInterpMode, keys: &[TimelineTransformKey], time: f32) -> Option<Vec3> {
    let first = keys.first()?;
    let last = keys.last()?;
    if !time.is_finite() || time <= first.time {
        return Some(Vec3::from_array(first.value));
    }
    if time >= last.time {
        return Some(Vec3::from_array(last.value));
    }
    let idx = keys.partition_point(|k| k.time <= time).saturating_sub(1);
    let k0 = keys[idx];
    if mode == CurveInterpMode::Stepped || time == k0.time {
        return Some(Vec3::from_array(k0.value));
    }
    let k1 = keys[idx + 1];
    let a = mode.remap_alpha((time - k0.time) / (k1.time - k0.time).max(1e-6));
    Some(Vec3::from_array(k0.value).lerp(Vec3::from_array(k1.value), a))
}

fn sample_quat(mode: CurveInterpMode, keys: &[TimelineQuatKey], time: f32) -> Option<Quat> {
    let first = keys.first()?;
    let last = keys.last()?;
    let norm = |v: [f32; 4]| Quat::from_array(v).normalize();
    if !time.is_finite() || time <= first.time {
        return Some(norm(first.value));
    }
    if time >= last.time {
        return Some(norm(last.value));
    }
    let idx = keys.partition_point(|k| k.time <= time).saturating_sub(1);
    let k0 = keys[idx];
    if mode == CurveInterpMode::Stepped || time == k0.time {
        return Some(norm(k0.value));
    }
    let k1 = keys[idx + 1];
    let a = mode.remap_alpha((time - k0.time) / (k1.time - k0.time).max(1e-6));
    Some(norm(k0.value).slerp(norm(k1.value), a))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_asset() -> TimelineAsset {
        TimelineAsset {
            version: TIMELINE_ASSET_VERSION,
            name: "IntroCutscene".into(),
            duration: 2.0,
            fps: 60.0,
            wrap_mode: TimelineWrapMode::Loop,
            tracks: vec![
                TimelineTrack {
                    id: 1,
                    name: "HeroTransform".into(),
                    binding: TimelineBinding::SelfRoot,
                    muted: false,
                    kind: TimelineTrackKind::Transform {
                        mode: CurveInterpMode::Linear,
                        translation: vec![
                            TimelineTransformKey { time: 0.0, value: [0.0, 0.0, 0.0] },
                            TimelineTransformKey { time: 2.0, value: [10.0, 0.0, 0.0] },
                        ],
                        rotation: vec![
                            TimelineQuatKey { time: 0.0, value: Quat::IDENTITY.to_array() },
                            TimelineQuatKey { time: 2.0, value: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array() },
                        ],
                        scale: vec![],
                    },
                },
                TimelineTrack {
                    id: 2,
                    name: "Light".into(),
                    binding: TimelineBinding::RelativePath("Sun".into()),
                    muted: false,
                    kind: TimelineTrackKind::Property {
                        property: GenericProperty::DirLightIntensity,
                        mode: CurveInterpMode::Linear,
                        keys: vec![
                            TimelinePropertyKey { time: 0.0, values: [1.0, 0.0, 0.0] },
                            TimelinePropertyKey { time: 2.0, values: [5.0, 0.0, 0.0] },
                        ],
                    },
                },
                TimelineTrack {
                    id: 3,
                    name: "Active".into(),
                    binding: TimelineBinding::Slot(7),
                    muted: false,
                    kind: TimelineTrackKind::Activation { clips: vec![TimelineActivationClip { start: 0.5, end: 1.5 }] },
                },
                TimelineTrack {
                    id: 4,
                    name: "Cam".into(),
                    binding: TimelineBinding::SelfRoot,
                    muted: false,
                    kind: TimelineTrackKind::Camera { clips: vec![TimelineCameraClip { start: 0.0, end: 1.0, fov_degrees: Some(60.0) }] },
                },
                TimelineTrack {
                    id: 5,
                    name: "Events".into(),
                    binding: TimelineBinding::SelfRoot,
                    muted: false,
                    kind: TimelineTrackKind::Event {
                        markers: vec![
                            TimelineEventMarker { time: 0.0, name: "Start".into(), payload: "".into() },
                            TimelineEventMarker { time: 1.9, name: "EndCue".into(), payload: "fade".into() },
                        ],
                    },
                },
            ],
        }
    }

    #[test]
    fn timeline_validation_and_binary_ron_roundtrip() {
        let asset = sample_asset();
        asset.validate().unwrap();
        let bin = asset.encode_bin().unwrap();
        assert!(bin.starts_with(TIMELINE_BIN_MAGIC));
        assert_eq!(TimelineAsset::from_bytes(&bin).unwrap(), asset);

        #[cfg(feature = "ron-format")]
        {
            let ron_text = asset.to_ron().unwrap();
            assert_eq!(TimelineAsset::from_ron(&ron_text).unwrap(), asset);
            assert_eq!(TimelineAsset::from_bytes(ron_text.as_bytes()).unwrap(), asset);
        }

        let mut bad = asset.clone();
        bad.tracks.push(bad.tracks[0].clone());
        assert!(bad.validate().is_err());
        let mut bad_fps = asset.clone();
        bad_fps.fps = 500.0;
        assert!(bad_fps.validate().is_err());
        let mut bad_evt = asset;
        if let TimelineTrackKind::Event { markers } = &mut bad_evt.tracks[4].kind {
            markers[0].name = "  ".into();
        }
        assert!(bad_evt.validate().is_err());
    }

    #[test]
    fn timeline_sampling_intervals_and_wraparound_events() {
        let asset = sample_asset();
        assert_eq!(asset.wrap_time(2.5, TimelineWrapMode::Loop), (0.5, false));
        assert_eq!(asset.wrap_time(2.5, TimelineWrapMode::Once), (2.0, true));
        assert_eq!(asset.wrap_time(2.5, TimelineWrapMode::Hold), (2.0, false));

        if let TimelineTrackKind::Transform { mode, translation, rotation, scale } = &asset.tracks[0].kind {
            let (t, r, s) = TimelineAsset::sample_transform(*mode, translation, rotation, scale, 1.0);
            assert!((t.unwrap().x - 5.0).abs() < 1e-5);
            assert!(r.unwrap().abs_diff_eq(Quat::from_rotation_y(std::f32::consts::FRAC_PI_4), 1e-5));
            assert!(s.is_none());
        }
        if let TimelineTrackKind::Property { mode, keys, .. } = &asset.tracks[1].kind {
            assert!((TimelineAsset::sample_property(*mode, keys, 1.0).unwrap()[0] - 3.0).abs() < 1e-5);
        }
        if let TimelineTrackKind::Activation { clips } = &asset.tracks[2].kind {
            assert!(!TimelineAsset::is_active_at(clips, 0.4));
            assert!(TimelineAsset::is_active_at(clips, 0.5));
            assert!(!TimelineAsset::is_active_at(clips, 1.5));
        }
        if let TimelineTrackKind::Camera { clips } = &asset.tracks[3].kind {
            assert_eq!(TimelineAsset::active_camera_at(clips, 0.5).unwrap().fov_degrees, Some(60.0));
            assert!(TimelineAsset::active_camera_at(clips, 1.0).is_none());
        }
        let wrapped = asset.collect_events_in_window(1.8, 0.2, true);
        assert_eq!(wrapped.iter().map(|(_, m)| m.name.as_str()).collect::<Vec<_>>(), vec!["Start", "EndCue"]);
        let steady = asset.collect_events_in_window(0.0, 0.5, false);
        assert!(steady.is_empty());
    }
}
