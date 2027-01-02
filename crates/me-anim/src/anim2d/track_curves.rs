//! Sparse per-key interpolation modes and Hermite tangents for 2D clip tracks.

use super::track::{BonePoseKey2D, Key2D, TrackError2D, TrackProperty2D, shortest_angle_delta_deg};
use crate::clip::{CurveInterpMode, hermite_scalar, key_at_or_before, sorted_find_by, sorted_remove_by, sorted_upsert_by};
use me_base::JointPose2D;
use serde::{Deserialize, Serialize};

pub const MAX_CURVE_AXES_2D: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyCurve2D {
    /// Interpolation mode to the next key. `None` inherits the track's `interpolation`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<CurveInterpMode>,
    /// Incoming slopes in value units per second. Omitted axes have zero slope.
    #[serde(default, skip_serializing_if = "no_tangent")]
    pub in_tangent: [Option<f32>; MAX_CURVE_AXES_2D],
    /// Outgoing slopes in value units per second. Omitted axes have zero slope.
    #[serde(default, skip_serializing_if = "no_tangent")]
    pub out_tangent: [Option<f32>; MAX_CURVE_AXES_2D],
}

fn no_tangent(slopes: &[Option<f32>; MAX_CURVE_AXES_2D]) -> bool {
    slopes.iter().all(Option::is_none)
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyCurveEntry2D {
    pub tick: u32,
    pub curve: KeyCurve2D,
}

pub fn supports_key_curves(property: TrackProperty2D) -> bool {
    !matches!(property, TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame)
}

pub fn axis_count(property: TrackProperty2D) -> usize {
    match property {
        TrackProperty2D::SpriteFrame | TrackProperty2D::ImageFrame => 0,
        TrackProperty2D::BonePose2D(_) => 5,
        TrackProperty2D::SpriteRgb | TrackProperty2D::ImageRgb | TrackProperty2D::TextRgb | TrackProperty2D::LocalTranslation => 3,
        TrackProperty2D::AnchoredPosition => 2,
        TrackProperty2D::SpriteOpacity | TrackProperty2D::ImageOpacity | TrackProperty2D::TextOpacity | TrackProperty2D::ImageFillAmount => 1,
        TrackProperty2D::Generic(prop) => prop.axis_count(),
    }
}

pub fn supports_tangent_axis(property: TrackProperty2D, axis: usize) -> bool {
    supports_key_curves(property)
        && axis < axis_count(property)
        && !(matches!(property, TrackProperty2D::BonePose2D(_)) && axis == 2)
}

impl KeyCurve2D {
    pub fn valid_for(self, property: TrackProperty2D) -> bool {
        if !supports_key_curves(property) {
            return false;
        }
        self.in_tangent
            .into_iter()
            .enumerate()
            .chain(self.out_tangent.into_iter().enumerate())
            .all(|(axis, slope)| match slope {
                None => true,
                Some(value) => value.is_finite() && supports_tangent_axis(property, axis),
            })
    }
}

fn find(curves: &[KeyCurveEntry2D], tick: u32) -> Result<usize, usize> {
    sorted_find_by(curves, |entry| entry.tick.cmp(&tick))
}

pub(super) fn at(curves: &[KeyCurveEntry2D], tick: u32) -> KeyCurve2D {
    find(curves, tick).ok().map_or_else(KeyCurve2D::default, |index| curves[index].curve)
}

fn normalize_curve(mut curve: KeyCurve2D) -> KeyCurve2D {
    for slope in curve.in_tangent.iter_mut().chain(curve.out_tangent.iter_mut()) {
        if let Some(v) = slope && *v == 0.0 {
            *v = 0.0;
        }
    }
    curve
}

pub(super) fn set(curves: &mut Vec<KeyCurveEntry2D>, tick: u32, curve: KeyCurve2D) -> bool {
    let curve = normalize_curve(curve);
    if at(curves, tick) == curve {
        return false;
    }
    if curve == KeyCurve2D::default() {
        remove_tick(curves, tick);
    } else {
        insert(curves, KeyCurveEntry2D { tick, curve });
    }
    true
}

fn insert(curves: &mut Vec<KeyCurveEntry2D>, entry: KeyCurveEntry2D) {
    let tick = entry.tick;
    sorted_upsert_by(curves, entry, |existing| existing.tick.cmp(&tick));
}

pub(super) fn remove_tick(curves: &mut Vec<KeyCurveEntry2D>, tick: u32) -> Option<KeyCurveEntry2D> {
    sorted_remove_by(curves, |entry| entry.tick.cmp(&tick))
}

pub(super) fn move_tick(curves: &mut Vec<KeyCurveEntry2D>, from: u32, to: u32) {
    if from == to {
        return;
    }
    remove_tick(curves, to);
    if let Some(mut entry) = remove_tick(curves, from) {
        entry.tick = to;
        insert(curves, entry);
    }
}

pub(super) fn clamp_duration(curves: &mut Vec<KeyCurveEntry2D>, max_tick: u32) {
    curves.retain(|entry| entry.tick <= max_tick);
}

pub(super) fn validate_curves(
    curves: &[KeyCurveEntry2D],
    key_ticks: &[u32],
    property: TrackProperty2D,
    duration: u32,
) -> Option<TrackError2D> {
    if curves.is_empty() {
        return None;
    }
    if !supports_key_curves(property) {
        return Some(TrackError2D::InvalidKeyCurve(curves[0].tick));
    }
    let mut previous = None;
    for entry in curves {
        let ordered = previous.is_none_or(|prev| prev < entry.tick);
        if entry.tick > duration
            || !ordered
            || key_ticks.binary_search(&entry.tick).is_err()
            || !entry.curve.valid_for(property)
        {
            return Some(TrackError2D::InvalidKeyCurve(entry.tick));
        }
        previous = Some(entry.tick);
    }
    None
}

#[inline]
fn lerp_f32(a: f32, b: f32, weight: f32) -> f32 {
    let (a, b, weight) = (f64::from(a), f64::from(b), f64::from(weight));
    (a + (b - a) * weight) as f32
}

#[inline]
fn sample_component(
    v0: f32,
    v1: f32,
    a: f32,
    dt_seconds: f64,
    mode: CurveInterpMode,
    blend: f32,
    out_slope: f32,
    in_slope: f32,
) -> f32 {
    if mode == CurveInterpMode::Smooth && (out_slope != 0.0 || in_slope != 0.0) {
        hermite_scalar(v0, v1, a, dt_seconds, blend, out_slope, in_slope)
    } else {
        lerp_f32(v0, v1, blend)
    }
}

fn segment_params(
    left_tick: u32,
    right_tick: u32,
    tick: f64,
    curves: &[KeyCurveEntry2D],
    mode: CurveInterpMode,
    ticks_per_second: u32,
) -> (f32, f32, f64, KeyCurve2D, KeyCurve2D) {
    let dt_ticks = f64::from(right_tick.saturating_sub(left_tick));
    let a = ((tick - f64::from(left_tick)) / dt_ticks.max(1e-6)) as f32;
    let blend = mode.remap_alpha(a);
    let dt_seconds = dt_ticks / f64::from(ticks_per_second.max(1));
    (a, blend, dt_seconds, at(curves, left_tick), at(curves, right_tick))
}

pub(super) fn sample_scalar_curved(
    keys: &[Key2D<f32>],
    curves: &[KeyCurveEntry2D],
    tick: f64,
    fallback: CurveInterpMode,
    ticks_per_second: u32,
    clamp: impl Fn(f32) -> f32,
) -> Option<f32> {
    let index = key_at_or_before(keys, |key| f64::from(key.tick) <= tick);
    let left = keys.get(index)?;
    let mode = at(curves, left.tick).mode.unwrap_or(fallback);
    if tick <= f64::from(left.tick) || mode == CurveInterpMode::Stepped {
        return Some(left.value);
    }
    let Some(right) = keys.get(index + 1) else {
        return Some(left.value);
    };
    let (a, blend, dt_seconds, left_c, right_c) = segment_params(left.tick, right.tick, tick, curves, mode, ticks_per_second);
    let out_s = left_c.out_tangent[0].unwrap_or(0.0);
    let in_s = right_c.in_tangent[0].unwrap_or(0.0);
    let val = sample_component(left.value, right.value, a, dt_seconds, mode, blend, out_s, in_s);
    Some(if mode == CurveInterpMode::Smooth && (out_s != 0.0 || in_s != 0.0) { clamp(val) } else { val })
}

pub(super) fn sample_array_curved<const N: usize>(
    keys: &[Key2D<[f32; N]>],
    curves: &[KeyCurveEntry2D],
    tick: f64,
    fallback: CurveInterpMode,
    ticks_per_second: u32,
    clamp: impl Fn(f32) -> f32,
) -> Option<[f32; N]> {
    let index = key_at_or_before(keys, |key| f64::from(key.tick) <= tick);
    let left = keys.get(index)?;
    let mode = at(curves, left.tick).mode.unwrap_or(fallback);
    if tick <= f64::from(left.tick) || mode == CurveInterpMode::Stepped {
        return Some(left.value);
    }
    let Some(right) = keys.get(index + 1) else {
        return Some(left.value);
    };
    let (a, blend, dt_seconds, left_c, right_c) = segment_params(left.tick, right.tick, tick, curves, mode, ticks_per_second);
    Some(std::array::from_fn(|axis| {
        let out_s = left_c.out_tangent[axis].unwrap_or(0.0);
        let in_s = right_c.in_tangent[axis].unwrap_or(0.0);
        let val = sample_component(left.value[axis], right.value[axis], a, dt_seconds, mode, blend, out_s, in_s);
        if mode == CurveInterpMode::Smooth && (out_s != 0.0 || in_s != 0.0) { clamp(val) } else { val }
    }))
}

pub(super) fn sample_bone_pose_curved(
    keys: &[BonePoseKey2D],
    curves: &[KeyCurveEntry2D],
    tick: f64,
    fallback: CurveInterpMode,
    ticks_per_second: u32,
) -> Option<JointPose2D> {
    let index = key_at_or_before(keys, |key| f64::from(key.tick) <= tick);
    let left = keys.get(index)?;
    let mode = at(curves, left.tick).mode.unwrap_or(fallback);
    if tick <= f64::from(left.tick) || mode == CurveInterpMode::Stepped {
        return Some(left.pose());
    }
    let Some(right) = keys.get(index + 1) else {
        return Some(left.pose());
    };
    let (a, blend, dt_seconds, left_c, right_c) = segment_params(left.tick, right.tick, tick, curves, mode, ticks_per_second);
    let (l, r) = (left.pose(), right.pose());
    let translation = std::array::from_fn(|i| {
        sample_component(l.translation[i], r.translation[i], a, dt_seconds, mode, blend, left_c.out_tangent[i].unwrap_or(0.0), right_c.in_tangent[i].unwrap_or(0.0))
    });
    // Axis 2 is rotation_deg: always interpolate along the shortest arc without Hermite tangents.
    let rotation_deg = l.rotation_deg + shortest_angle_delta_deg(l.rotation_deg, r.rotation_deg) * blend;
    let scale = std::array::from_fn(|i| {
        let axis = 3 + i;
        sample_component(l.scale[i], r.scale[i], a, dt_seconds, mode, blend, left_c.out_tangent[axis].unwrap_or(0.0), right_c.in_tangent[axis].unwrap_or(0.0))
    });
    Some(JointPose2D { translation, rotation_deg, scale })
}
