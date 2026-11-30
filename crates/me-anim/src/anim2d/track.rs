//! Integer-keyed 2D tracks, discrete frame references, and interpolated properties.

use super::asset::SpriteFrameRef;
use crate::clip::{CurveInterpMode, key_at_or_before};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, fmt};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key2D<T> {
    pub tick: u32,
    pub value: T,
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
}

impl TrackProperty2D {
    pub const ALL: [Self; 9] = [Self::SpriteFrame, Self::ImageFrame, Self::SpriteRgb, Self::ImageRgb, Self::TextRgb, Self::SpriteOpacity, Self::ImageOpacity, Self::TextOpacity, Self::AnchoredPosition];

    pub fn empty_kind(self) -> TrackKind2D {
        match self {
            Self::SpriteFrame => TrackKind2D::SpriteFrame { keys: Vec::new() },
            Self::ImageFrame => TrackKind2D::ImageFrame { keys: Vec::new() },
            Self::SpriteRgb => TrackKind2D::SpriteRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::ImageRgb => TrackKind2D::ImageRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::TextRgb => TrackKind2D::TextRgb { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::SpriteOpacity => TrackKind2D::SpriteOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::ImageOpacity => TrackKind2D::ImageOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::TextOpacity => TrackKind2D::TextOpacity { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
            Self::AnchoredPosition => TrackKind2D::AnchoredPosition { interpolation: CurveInterpMode::Linear, keys: Vec::new() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
}

fn linear() -> CurveInterpMode {
    CurveInterpMode::Linear
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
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
            Self::ImageOpacity { .. } => TrackProperty2D::ImageOpacity,
            Self::TextOpacity { .. } => TrackProperty2D::TextOpacity,
            Self::AnchoredPosition { .. } => TrackProperty2D::AnchoredPosition,
        }
    }

    pub fn interpolation(&self) -> CurveInterpMode {
        match self {
            Self::SpriteFrame { .. } | Self::ImageFrame { .. } => CurveInterpMode::Stepped,
            Self::SpriteRgb { interpolation, .. } | Self::ImageRgb { interpolation, .. } | Self::TextRgb { interpolation, .. } => *interpolation,
            Self::SpriteOpacity { interpolation, .. } | Self::ImageOpacity { interpolation, .. } | Self::TextOpacity { interpolation, .. } => *interpolation,
            Self::AnchoredPosition { interpolation, .. } => *interpolation,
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
                sample_keys(keys, tick, *interpolation, lerp_array).map(TrackValue2D::Rgb)
            }
            Self::SpriteOpacity { keys, interpolation } | Self::ImageOpacity { keys, interpolation } | Self::TextOpacity { keys, interpolation } => {
                sample_keys(keys, tick, *interpolation, lerp).map(TrackValue2D::Opacity)
            }
            Self::AnchoredPosition { keys, interpolation } => {
                sample_keys(keys, tick, *interpolation, lerp_array).map(TrackValue2D::AnchoredPosition)
            }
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
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } => key_ticks(keys),
            Self::AnchoredPosition { keys, .. } => key_ticks(keys),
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
            (Self::AnchoredPosition { keys, .. }, TrackValue2D::AnchoredPosition(value)) if valid_position(&value) => {
                upsert_key(keys, Key2D { tick, value });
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
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } => move_key(keys, from_tick, to_tick),
            Self::AnchoredPosition { keys, .. } => move_key(keys, from_tick, to_tick),
        }
    }

    pub fn delete_key(&mut self, tick: u32) -> bool {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => delete_key(keys, tick).is_some(),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => delete_key(keys, tick).is_some(),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } => delete_key(keys, tick).is_some(),
            Self::AnchoredPosition { keys, .. } => delete_key(keys, tick).is_some(),
        }
    }

    fn validation_error(&self, duration: u32) -> Option<TrackError2D> {
        match self {
            Self::SpriteFrame { keys } | Self::ImageFrame { keys } => validate_keys(keys, duration, valid_sprite_frame),
            Self::SpriteRgb { keys, .. } | Self::ImageRgb { keys, .. } | Self::TextRgb { keys, .. } => validate_keys(keys, duration, valid_rgb),
            Self::SpriteOpacity { keys, .. } | Self::ImageOpacity { keys, .. } | Self::TextOpacity { keys, .. } => validate_keys(keys, duration, valid_channel),
            Self::AnchoredPosition { keys, .. } => validate_keys(keys, duration, valid_position),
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

fn valid_position(value: &[f32; 2]) -> bool {
    value.iter().all(|n| n.is_finite())
}

fn validate_keys<T>(keys: &[Key2D<T>], duration: u32, valid_value: impl Fn(&T) -> bool) -> Option<TrackError2D> {
    let mut previous = None;
    for key in keys {
        if key.tick > duration {
            return Some(TrackError2D::TickOutOfBounds(key.tick));
        }
        if previous.is_some_and(|tick| tick >= key.tick) {
            return Some(TrackError2D::KeysNotStrictlyIncreasing(key.tick));
        }
        if !valid_value(&key.value) {
            return Some(TrackError2D::InvalidValue(key.tick));
        }
        previous = Some(key.tick);
    }
    None
}

fn key_ticks<T>(keys: &[Key2D<T>]) -> Vec<u32> {
    keys.iter().map(|key| key.tick).collect()
}

fn upsert_key<T>(keys: &mut Vec<Key2D<T>>, key: Key2D<T>) {
    match keys.binary_search_by_key(&key.tick, |item| item.tick) {
        Ok(index) => keys[index] = key,
        Err(index) => keys.insert(index, key),
    }
}

fn delete_key<T>(keys: &mut Vec<Key2D<T>>, tick: u32) -> Option<Key2D<T>> {
    let index = keys.binary_search_by_key(&tick, |item| item.tick).ok()?;
    Some(keys.remove(index))
}

fn move_key<T>(keys: &mut Vec<Key2D<T>>, from_tick: u32, to_tick: u32) -> bool {
    if from_tick == to_tick {
        return false;
    }
    let Some(mut key) = delete_key(keys, from_tick) else {
        return false;
    };
    key.tick = to_tick;
    upsert_key(keys, key);
    true
}

fn sample_keys<T: Copy>(keys: &[Key2D<T>], tick: f64, mode: CurveInterpMode, interpolate: impl Fn(T, T, f32) -> T) -> Option<T> {
    let index = key_at_or_before(keys, |key| f64::from(key.tick) <= tick);
    let left = keys.get(index)?;
    if tick <= f64::from(left.tick) || mode == CurveInterpMode::Stepped {
        return Some(left.value);
    }
    let Some(right) = keys.get(index + 1) else {
        return Some(left.value);
    };
    let alpha = mode.remap_alpha(((tick - f64::from(left.tick)) / f64::from(right.tick - left.tick)) as f32);
    Some(interpolate(left.value, right.value, alpha))
}

fn lerp(a: f32, b: f32, weight: f32) -> f32 {
    // Use a wider intermediate to keep opposite finite position endpoints finite.
    let (a, b, weight) = (f64::from(a), f64::from(b), f64::from(weight));
    (a + (b - a) * weight) as f32
}

fn lerp_array<const N: usize>(a: [f32; N], b: [f32; N], weight: f32) -> [f32; N] {
    std::array::from_fn(|axis| lerp(a[axis], b[axis], weight))
}
