//! Integer-keyed 2D tracks, discrete frame references, and interpolated properties.

use super::asset::SpriteFrameRef;
use crate::clip::{CurveInterpMode, key_at_or_before};
use me_base::JointPose2D;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct Key2D<T> {
    pub tick: u32,
    pub value: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct BonePoseKey2D {
    pub tick: u32,
    pub translation: [f32; 2],
    pub rotation_deg: f32,
    pub scale: [f32; 2],
}

impl BonePoseKey2D {
    pub fn new(tick: u32, pose: JointPose2D) -> Self {
        Self { tick, translation: pose.translation, rotation_deg: pose.rotation_deg, scale: pose.scale }
    }

    pub fn pose(&self) -> JointPose2D {
        JointPose2D { translation: self.translation, rotation_deg: self.rotation_deg, scale: self.scale }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum TrackProperty2D {
    SpriteFrame,
    ImageFrame,
    SpriteRgb,
    ImageRgb,
    TextRgb,
    SpriteOpacity,
    ImageOpacity,
    TextOpacity,
    AnchoredPosition,
    BonePose2D(u32),
    ImageFillAmount,
    LocalTranslation,
}

impl TrackProperty2D {
    /// Built-in properties that can be listed without a resolved skeleton.
    pub const ALL: [Self; 11] = [Self::SpriteFrame, Self::ImageFrame, Self::SpriteRgb, Self::ImageRgb, Self::TextRgb, Self::SpriteOpacity, Self::ImageOpacity, Self::TextOpacity, Self::AnchoredPosition, Self::ImageFillAmount, Self::LocalTranslation];

    pub fn empty_kind(self) -> TrackKind2D {
        match self {
            Self::SpriteFrame => TrackKind2D::SpriteFrame { keys: Vec::new() },
            Self::ImageFrame => TrackKind2D::ImageFrame { keys: Vec::new() },
            Self::SpriteRgb => TrackKind2D::SpriteRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::ImageRgb => TrackKind2D::ImageRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::TextRgb => TrackKind2D::TextRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::SpriteOpacity => TrackKind2D::SpriteOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::ImageFillAmount => TrackKind2D::ImageFillAmount { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::ImageOpacity => TrackKind2D::ImageOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::TextOpacity => TrackKind2D::TextOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::LocalTranslation => TrackKind2D::LocalTranslation { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::AnchoredPosition => TrackKind2D::AnchoredPosition { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::BonePose2D(joint_id) => TrackKind2D::BonePose2D { joint_id, interpolation: CurveInterpMode::Linear, keys: Vec::new() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum TrackKind2D {
    SpriteFrame { keys: Vec<Key2D<SpriteFrameRef>> },
    ImageFrame { keys: Vec<Key2D<SpriteFrameRef>> },
    SpriteRgb {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<[f32; 3]>>,
    },
    ImageRgb {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<[f32; 3]>>,
    },
    TextRgb {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<[f32; 3]>>,
    },
    SpriteOpacity {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<f32>>,
    },
    ImageOpacity {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<f32>>,
    },
    TextOpacity {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<f32>>,
    },
    AnchoredPosition {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<[f32; 2]>>,
    },
    BonePose2D {
        joint_id: u32,
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<BonePoseKey2D>,
    },
    ImageFillAmount {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<f32>>,
    },
    LocalTranslation {
        #[serde(default = "linear")]
        interpolation: CurveInterpMode,
        keys: Vec<Key2D<[f32; 3]>>,
    },
}

fn linear() -> CurveInterpMode {
    CurveInterpMode::Linear
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct Track2D {
    pub slot: u32,
    pub kind: TrackKind2D,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TrackValue2D {
    SpriteFrame(SpriteFrameRef),
    Rgb([f32; 3]),
    Opacity(f32),
    AnchoredPosition([f32; 2]),
    BonePose2D(JointPose2D),
    ImageFillAmount(f32),
    LocalTranslation([f32; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackSample2D {
    pub slot: u32,
    pub property: TrackProperty2D,
    pub value: TrackValue2D,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackError2D {
    DuplicateTrack,
    InvalidJointId,
    TickOutOfBounds(u32),
    KeysNotStrictlyIncreasing(u32),
    InvalidValue(u32),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TrackDiagnostic2D {
    pub track_index: usize,
    pub slot: u32,
    pub property: TrackProperty2D,
    pub reason: TrackError2D,
}

impl fmt::Display for TrackDiagnostic2D {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "2D clip track {} (slot {}, {:?}): {:?}", self.track_index, self.slot, self.property, self.reason)
    }
}

impl Track2D {
    pub fn sample_at_tick(&self, tick: f64) -> Option<TrackSample2D> {
        Some(TrackSample2D { slot: self.slot, property: self.kind.property(), value: self.kind.sample_at_tick(tick)? })
    }

    pub(super) fn diagnostic(&self, track_index: usize, duration: u32, seen: &mut HashSet<(u32, TrackProperty2D)>) -> Option<TrackDiagnostic2D> {
        let property = self.kind.property();
        let reason = self.kind.validation_error(duration).or_else(|| {
            (!seen.insert((self.slot, property))).then_some(TrackError2D::DuplicateTrack)
        })?;
        Some(TrackDiagnostic2D { track_index, slot: self.slot, property, reason })
    }
}

impl TrackKind2D {
    pub fn property(&self) -> TrackProperty2D {
        match self {
            Self::SpriteFrame { .. } => TrackProperty2D::SpriteFrame,
            Self::ImageFrame { .. } => TrackProperty2D::ImageFrame,
            Self::SpriteRgb { .. } => TrackProperty2D::SpriteRgb,
            Self::ImageRgb { .. } => TrackProperty2D::ImageRgb,
            Self::TextRgb { .. } => TrackProperty2D::TextRgb,
            Self::SpriteOpacity { .. } => TrackProperty2D::SpriteOpacity,
            Self::ImageFillAmount { .. } => TrackProperty2D::ImageFillAmount,
            Self::ImageOpacity { .. } => TrackProperty2D::ImageOpacity,
            Self::TextOpacity { .. } => TrackProperty2D::TextOpacity,
            Self::AnchoredPosition { .. } => TrackProperty2D::AnchoredPosition,
            Self::LocalTranslation { .. } => TrackProperty2D::LocalTranslation,
            Self::BonePose2D { joint_id, .. } => TrackProperty2D::BonePose2D(*joint_id),
        }
    }

    pub fn interpolation(&self) -> CurveInterpMode {
        match self {
            Self::SpriteFrame { .. } | Self::ImageFrame { .. } => CurveInterpMode::Stepped,
            Self::SpriteRgb { interpolation, .. } | Self::ImageRgb { interpolation, .. } | Self::TextRgb { interpolation, .. } => *interpolation,
            Self::SpriteOpacity { interpolation, .. } | Self::ImageOpacity { interpolation, .. } | Self::TextOpacity { interpolation, .. } => *interpolation,
            Self::AnchoredPosition { interpolation, .. } | Self::LocalTranslation { interpolation, .. } | Self::BonePose2D { interpolation, .. } | Self::ImageFillAmount { interpolation, .. } => *interpolation,
        }
    }

    pub fn sample_at_tick(&self, tick: f64) -> Option<TrackValue2D> {
        if !tick.is_finite() {
            return None;
        }
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => {
                let index = key_at_or_before(keys, |key| f64::from(key.tick) <= tick);
                keys.get(index).map(|key| TrackValue2D::SpriteFrame(key.value.clone()))
            }
            Self::SpriteRgb { keys, interpolation } | Self::ImageRgb { keys, interpolation } | Self::TextRgb { keys, interpolation } => {
                sample_keys(keys, tick, *interpolation, |key| key.value, lerp_array).map(TrackValue2D::Rgb)
            }
            Self::SpriteOpacity { keys, interpolation } | Self::ImageOpacity { keys, interpolation } | Self::TextOpacity { keys, interpolation } => {
                sample_keys(keys, tick, *interpolation, |key| key.value, lerp).map(TrackValue2D::Opacity)
            }
            Self::ImageFillAmount { keys, interpolation } => sample_keys(keys, tick, *interpolation, |key| key.value, lerp).map(TrackValue2D::ImageFillAmount),
            Self::AnchoredPosition { keys, interpolation } => {
                sample_keys(keys, tick, *interpolation, |key| key.value, lerp_array).map(TrackValue2D::AnchoredPosition)
            }
            Self::LocalTranslation { keys, interpolation } => sample_keys(keys, tick, *interpolation, |key| key.value, lerp_array).map(TrackValue2D::LocalTranslation),
            Self::BonePose2D { joint_id: 0, .. } => None,
            Self::BonePose2D { keys, interpolation, .. } => sample_keys(keys, tick, *interpolation, BonePoseKey2D::pose, lerp_bone_pose).filter(|pose| pose.is_finite()).map(TrackValue2D::BonePose2D),
        }
    }

    pub fn sprite_frames(&self) -> impl Iterator<Item = &SpriteFrameRef> {
        let keys: &[_] = match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => keys,
            _ => &[],
        };
        keys.iter().map(|key| &key.value)
    }

    pub fn key_ticks(&self) -> Vec<u32> {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => key_ticks(keys),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => key_ticks(keys),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } | Self::ImageFillAmount { keys, .. } => key_ticks(keys),
            Self::AnchoredPosition { keys, .. } => key_ticks(keys),
            Self::LocalTranslation { keys, .. } => key_ticks(keys),
            Self::BonePose2D { keys, .. } => key_ticks(keys),
        }
    }

    /// Insert or replace exactly one tick. Clip duration is checked by the caller or on save.
    pub fn upsert_key(&mut self, tick: u32, value: TrackValue2D) -> bool {
        match (self, value) {
            (Self::SpriteFrame { keys } | Self::ImageFrame { keys }, TrackValue2D::SpriteFrame(value)) if valid_sprite_frame(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. }, TrackValue2D::Rgb(value)) if valid_rgb(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. }, TrackValue2D::Opacity(value)) if valid_channel(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::ImageFillAmount { keys, .. }, TrackValue2D::ImageFillAmount(value)) if valid_channel(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::AnchoredPosition { keys, .. }, TrackValue2D::AnchoredPosition(value)) if valid_position(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::LocalTranslation { keys, .. }, TrackValue2D::LocalTranslation(value)) if valid_position(&value) => {
                upsert_key(keys, Key2D { tick, value });
                true
            }
            (Self::BonePose2D { joint_id, keys, .. }, TrackValue2D::BonePose2D(pose)) if *joint_id != 0 && pose.is_finite() => {
                upsert_key(keys, BonePoseKey2D::new(tick, pose));
                true
            }
            _ => false,
        }
    }

    /// Move and replace an occupied destination in one edit for the caller's undo transaction.
    pub fn move_key(&mut self, from_tick: u32, to_tick: u32) -> bool {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => move_key(keys, from_tick, to_tick),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => move_key(keys, from_tick, to_tick),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } | Self::ImageFillAmount { keys, .. } => move_key(keys, from_tick, to_tick),
            Self::AnchoredPosition { keys, .. } => move_key(keys, from_tick, to_tick),
            Self::LocalTranslation { keys, .. } => move_key(keys, from_tick, to_tick),
            Self::BonePose2D { keys, .. } => move_key(keys, from_tick, to_tick),
        }
    }

    pub fn delete_key(&mut self, tick: u32) -> bool {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => delete_key(keys, tick).is_some(),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => delete_key(keys, tick).is_some(),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } | Self::ImageFillAmount { keys, .. } => delete_key(keys, tick).is_some(),
            Self::AnchoredPosition { keys, .. } => delete_key(keys, tick).is_some(),
            Self::LocalTranslation { keys, .. } => delete_key(keys, tick).is_some(),
            Self::BonePose2D { keys, .. } => delete_key(keys, tick).is_some(),
        }
    }

    fn validation_error(&self, duration: u32) -> Option<TrackError2D> {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => validate_keys(keys, duration, |key| valid_sprite_frame(&key.value)),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => validate_keys(keys, duration, |key| valid_rgb(&key.value)),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } | Self::ImageFillAmount { keys, .. } => validate_keys(keys, duration, |key| valid_channel(&key.value)),
            Self::AnchoredPosition { keys, .. } => validate_keys(keys, duration, |key| valid_position(&key.value)),
            Self::LocalTranslation { keys, .. } => validate_keys(keys, duration, |key| valid_position(&key.value)),
            Self::BonePose2D { joint_id: 0, .. } => Some(TrackError2D::InvalidJointId),
            Self::BonePose2D { keys, .. } => validate_keys(keys, duration, |key| key.pose().is_finite()),
        }
    }
}

fn valid_sprite_frame(value: &SpriteFrameRef) -> bool {
    let path = &value.sprite_path;
    !value.sprite_guid.is_zero()
        && !path.starts_with('/')
        && !path.contains(['\\', ':', '\0'])
        && !path.split('/').any(|part| part == "..")
}

fn valid_channel(value: &f32) -> bool {
    (0.0..=1.0).contains(value)
}

fn valid_rgb(value: &[f32; 3]) -> bool {
    value.iter().all(valid_channel)
}

fn valid_position<const N: usize>(value: &[f32; N]) -> bool {
    value.iter().all(|n| n.is_finite())
}

trait TickedKey {
    fn tick(&self) -> u32;
    fn set_tick(&mut self, tick: u32);
}

impl<T> TickedKey for Key2D<T> {
    fn tick(&self) -> u32 { self.tick }
    fn set_tick(&mut self, tick: u32) { self.tick = tick; }
}

impl TickedKey for BonePoseKey2D {
    fn tick(&self) -> u32 { self.tick }
    fn set_tick(&mut self, tick: u32) { self.tick = tick; }
}

fn validate_keys<K: TickedKey>(keys: &[K], duration: u32, valid_value: impl Fn(&K) -> bool) -> Option<TrackError2D> {
    let mut previous = None;
    for key in keys {
        let tick = key.tick();
        if tick > duration {
            return Some(TrackError2D::TickOutOfBounds(tick));
        }
        if previous.is_some_and(|previous| previous >= tick) {
            return Some(TrackError2D::KeysNotStrictlyIncreasing(tick));
        }
        if !valid_value(key) {
            return Some(TrackError2D::InvalidValue(tick));
        }
        previous = Some(tick);
    }
    None
}

fn key_ticks<K: TickedKey>(keys: &[K]) -> Vec<u32> {
    keys.iter().map(TickedKey::tick).collect()
}

fn upsert_key<K: TickedKey>(keys: &mut Vec<K>, key: K) {
    match keys.binary_search_by_key(&key.tick(), TickedKey::tick) {
        Ok(index) => keys[index] = key,
        Err(index) => keys.insert(index, key),
    }
}

fn delete_key<K: TickedKey>(keys: &mut Vec<K>, tick: u32) -> Option<K> {
    let index = keys.binary_search_by_key(&tick, TickedKey::tick).ok()?;
    Some(keys.remove(index))
}

fn move_key<K: TickedKey>(keys: &mut Vec<K>, from_tick: u32, to_tick: u32) -> bool {
    if from_tick == to_tick {
        return false;
    }
    let Some(mut key) = delete_key(keys, from_tick) else {
        return false;
    };
    key.set_tick(to_tick);
    upsert_key(keys, key);
    true
}

fn sample_keys<K: TickedKey, T>(keys: &[K], tick: f64, mode: CurveInterpMode, value: impl Fn(&K) -> T, interpolate: impl Fn(T, T, f32) -> T) -> Option<T> {
    let index = key_at_or_before(keys, |key| f64::from(key.tick()) <= tick);
    let left = keys.get(index)?;
    let left_tick = f64::from(left.tick());
    if tick <= left_tick || mode == CurveInterpMode::Stepped {
        return Some(value(left));
    }
    let Some(right) = keys.get(index + 1) else {
        return Some(value(left));
    };
    let alpha = mode.remap_alpha(((tick - left_tick) / (f64::from(right.tick()) - left_tick)) as f32);
    Some(interpolate(value(left), value(right), alpha))
}

/// Shortest signed rotation from `from` to `to`, in degrees. A half-turn uses -180°.
pub fn shortest_angle_delta_deg(from: f32, to: f32) -> f32 {
    let (from, to) = (f64::from(from).rem_euclid(360.0), f64::from(to).rem_euclid(360.0));
    ((to - from + 180.0).rem_euclid(360.0) - 180.0) as f32
}

fn lerp_bone_pose(a: JointPose2D, b: JointPose2D, weight: f32) -> JointPose2D {
    JointPose2D {
        translation: lerp_array(a.translation, b.translation, weight),
        rotation_deg: a.rotation_deg + shortest_angle_delta_deg(a.rotation_deg, b.rotation_deg) * weight,
        scale: lerp_array(a.scale, b.scale, weight),
    }
}

fn lerp(a: f32, b: f32, weight: f32) -> f32 {
    // Use a wider intermediate to keep opposite finite position endpoints finite.
    let (a, b, weight) = (f64::from(a), f64::from(b), f64::from(weight));
    (a + (b - a) * weight) as f32
}

fn lerp_array<const N: usize>(a: [f32; N], b: [f32; N], weight: f32) -> [f32; N] {
    std::array::from_fn(|axis| lerp(a[axis], b[axis], weight))
}
