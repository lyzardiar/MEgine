//! Sparse Position and Scale curve overrides, stored against their authored key times.

use super::{CurveInterpMode, TimelinePlayer, key_at_or_before, relocate_key, sorted_find_by, sorted_remove_by, sorted_upsert_by};
use me_base::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineKeyCurve {
    /// Interpolation to the next key. `None` inherits the player's curve mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<CurveInterpMode>,
    /// Per-axis incoming slopes in value units per second. Omitted axes have zero slope.
    #[serde(default, skip_serializing_if = "no_tangent")]
    pub in_tangent: [Option<f32>; 3],
    /// Per-axis outgoing slopes in value units per second. Omitted axes have zero slope.
    #[serde(default, skip_serializing_if = "no_tangent")]
    pub out_tangent: [Option<f32>; 3],
}

fn no_tangent(slopes: &[Option<f32>; 3]) -> bool { slopes.iter().all(Option::is_none) }

impl TimelineKeyCurve {
    fn valid(self) -> bool { self.in_tangent.into_iter().chain(self.out_tangent).flatten().all(f32::is_finite) }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineKeyCurveEntry {
    pub time: f32,
    pub curve: TimelineKeyCurve,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineKeyCurves {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub position: Vec<TimelineKeyCurveEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scale: Vec<TimelineKeyCurveEntry>,
}

impl TimelineKeyCurves {
    pub fn is_empty(&self) -> bool { self.position.is_empty() && self.scale.is_empty() }

    /// Validate the curve overrides against the corresponding authored key times.
    pub fn validate<P, S>(&self, position_keys: &[(f32, P)], scale_keys: &[(f32, S)]) -> Result<(), String> {
        fn track<T>(curves: &[TimelineKeyCurveEntry], keys: &[(f32, T)], label: &str) -> Result<(), String> {
            for (index, entry) in curves.iter().enumerate() {
                let ordered = index == 0 || curves[index - 1].time < entry.time;
                if !entry.time.is_finite() || entry.time < 0.0 || !ordered || !entry.curve.valid() || keys.binary_search_by(|key| key.0.total_cmp(&entry.time)).is_err() {
                    return Err(format!("Invalid {label} key curve #{index}"));
                }
            }
            Ok(())
        }
        track(&self.position, position_keys, "Position")?;
        track(&self.scale, scale_keys, "Scale")
    }
}

impl TimelinePlayer {
    /// Read the authored curve for an existing Position (0) or Scale (2) key.
    pub fn key_curve(&self, track: u8, index: usize) -> Option<TimelineKeyCurve> {
        let (keys, curves) = match track {
            0 => (&self.translation_keys, &self.key_curves.position),
            2 => (&self.scale_keys, &self.key_curves.scale),
            _ => return None,
        };
        Some(at(curves, keys.get(index)?.0))
    }

    /// Replace the curve for an existing Position (0) or Scale (2) key. Returns whether it changed.
    pub fn set_key_curve(&mut self, track: u8, index: usize, curve: TimelineKeyCurve) -> bool {
        let (keys, curves) = match track {
            0 => (&self.translation_keys, &mut self.key_curves.position),
            2 => (&self.scale_keys, &mut self.key_curves.scale),
            _ => return false,
        };
        let Some(&(time, _)) = keys.get(index).filter(|(time, _)| time.is_finite() && *time >= 0.0) else { return false; };
        if !curve.valid() || at(curves, time) == curve { return false; }
        if curve == TimelineKeyCurve::default() { remove(curves, time); }
        else { insert(curves, TimelineKeyCurveEntry { time, curve }); }
        true
    }
}

fn find(curves: &[TimelineKeyCurveEntry], time: f32) -> Result<usize, usize> { sorted_find_by(curves, |entry| entry.time.total_cmp(&time)) }

fn at(curves: &[TimelineKeyCurveEntry], time: f32) -> TimelineKeyCurve { find(curves, time).ok().map_or_else(TimelineKeyCurve::default, |index| curves[index].curve) }

fn insert(curves: &mut Vec<TimelineKeyCurveEntry>, entry: TimelineKeyCurveEntry) {
    let time = entry.time;
    sorted_upsert_by(curves, entry, |existing| existing.time.total_cmp(&time));
}

pub(super) fn remove(curves: &mut Vec<TimelineKeyCurveEntry>, time: f32) -> Option<TimelineKeyCurveEntry> { sorted_remove_by(curves, |entry| entry.time.total_cmp(&time)) }

pub(super) fn move_key(keys: &mut [(f32, Vec3)], curves: &mut Vec<TimelineKeyCurveEntry>, index: usize, time: f32) -> Option<usize> {
    let old = keys.get(index)?.0;
    let index = relocate_key(keys, index, time)?;
    let new = keys[index].0;
    if new != old && let Some(mut entry) = remove(curves, old) {
        entry.time = new;
        insert(curves, entry);
    }
    Some(index)
}

/// Evaluate a scalar Hermite segment with slopes expressed in value units per second.
pub(crate) fn hermite_scalar(v0: f32, v1: f32, a: f32, dt_seconds: f64, blend: f32, out_slope: f32, in_slope: f32) -> f32 {
    let blend = f64::from(blend);
    let base = f64::from(v0) * (1.0 - blend) + f64::from(v1) * blend;
    if out_slope == 0.0 && in_slope == 0.0 {
        return base as f32;
    }
    // The Hermite basis is normalized in the segment, while slopes are authored per second.
    let u = f64::from(a.clamp(0.0, 1.0));
    let out_weight = u * (1.0 - u) * (1.0 - u) * dt_seconds;
    let in_weight = -u * u * (1.0 - u) * dt_seconds;
    let value = base + f64::from(out_slope) * out_weight + f64::from(in_slope) * in_weight;
    value.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32
}

pub(super) fn sample(keys: &[(f32, Vec3)], curves: &[TimelineKeyCurveEntry], time: f32, fallback: CurveInterpMode) -> Option<Vec3> {
    let &(first_time, first) = keys.first()?;
    if keys.len() == 1 || !time.is_finite() || time <= first_time { return Some(first); }
    let &(last_time, last) = keys.last().unwrap();
    if time >= last_time { return Some(last); }
    let index = key_at_or_before(keys, |(time_key, _)| *time_key <= time);
    let (t0, v0) = keys[index];
    let left = at(curves, t0);
    let mode = left.mode.unwrap_or(fallback);
    if mode == CurveInterpMode::Stepped || time == t0 { return Some(v0); }
    let (t1, v1) = keys[index + 1];
    let dt = t1 - t0;
    if !dt.is_finite() || dt <= 1e-6 { return Some(v0); }
    let a = (time - t0) / dt;
    let blend = mode.remap_alpha(a);
    let value = v0.lerp(v1, blend);
    if mode != CurveInterpMode::Smooth || curves.is_empty() { return Some(value); }

    let out = left.out_tangent.map(|slope| slope.unwrap_or(0.0));
    let incoming = at(curves, t1).in_tangent.map(|slope| slope.unwrap_or(0.0));
    if out == [0.0; 3] && incoming == [0.0; 3] { return Some(value); }
    let dt_seconds = f64::from(dt);
    Some(Vec3::from_array(std::array::from_fn(|axis| {
        if out[axis] == 0.0 && incoming[axis] == 0.0 { return value[axis]; }
        hermite_scalar(v0[axis], v1[axis], a, dt_seconds, blend, out[axis], incoming[axis])
    })))
}

#[cfg(test)]
mod tests;
