use super::{KEY_EPS, TimelinePlayer};

impl TimelinePlayer {
    /// Move the same set of keys by one bounded time offset. Return the new index and time of each input key.
    /// A stale source, duplicate selection, or occupied destination leaves every track unchanged.
    pub fn offset_keys(&mut self, selection: &[(u8, usize, f32)], delta: f64) -> Option<Vec<(usize, f32)>> {
        if selection.is_empty() || !delta.is_finite() || !self.duration.is_finite() || self.duration < 0.0 { return None; }
        let mut min_time = self.duration;
        let mut max_time = 0.0f32;
        for &(track, _, time) in selection {
            if track > 2 || !time.is_finite() || time < 0.0 || time > self.duration { return None; }
            min_time = min_time.min(time);
            max_time = max_time.max(time);
        }
        let delta = delta.clamp(-f64::from(min_time), f64::from(self.duration) - f64::from(max_time));
        let position = plan_key_offset(0, self.translation_keys.iter().map(|key| key.0), selection, delta)?;
        let rotation = plan_key_offset(1, self.rotation_keys.iter().map(|key| key.0), selection, delta)?;
        let scale = plan_key_offset(2, self.scale_keys.iter().map(|key| key.0), selection, delta)?;
        let mut result = vec![(0, 0.0); selection.len()];
        for (keys, curves, plan) in [(&mut self.translation_keys, &mut self.key_curves.position, &position), (&mut self.scale_keys, &mut self.key_curves.scale, &scale)] {
            if delta != 0.0 && !plan.is_empty() {
                let times: std::collections::HashMap<_, _> = plan.iter().filter_map(|&(time, old, input)| input.map(|_| (keys[old].0.to_bits(), time))).collect();
                for curve in curves.iter_mut() {
                    if let Some(&time) = times.get(&curve.time.to_bits()) { curve.time = time; }
                }
                curves.sort_by(|a, b| a.time.total_cmp(&b.time));
            }
            apply_key_offset(keys, plan, delta, &mut result);
        }
        apply_key_offset(&mut self.rotation_keys, &rotation, delta, &mut result);
        Some(result)
    }
}

// Ordered destination entries carry the source index and, for moved keys, the input selection index.
type KeyOffset = (f32, usize, Option<usize>);

fn plan_key_offset(track: u8, times: impl Iterator<Item = f32>, selection: &[(u8, usize, f32)], delta: f64) -> Option<Vec<KeyOffset>> {
    if !selection.iter().any(|key| key.0 == track) { return Some(Vec::new()); }
    let mut plan: Vec<KeyOffset> = times.enumerate().map(|(index, time)| (time, index, None)).collect();
    let mut changed = false;
    for (input, &(_, index, time)) in selection.iter().enumerate().filter(|(_, key)| key.0 == track) {
        let entry = plan.get_mut(index)?;
        if entry.0 != time || entry.2.is_some() { return None; }
        let target = if delta == 0.0 { time } else { (f64::from(time) + delta) as f32 };
        *entry = (target, index, Some(input));
        changed |= target != time;
    }
    if changed {
        plan.sort_by(|a, b| a.0.total_cmp(&b.0));
        if plan.windows(2).any(|pair| {
            let [a, b] = [pair[0], pair[1]];
            (a.2.is_some() || b.2.is_some()) && b.0 - a.0 < KEY_EPS
        }) { return None; }
    }
    Some(plan)
}

fn apply_key_offset<T: Copy>(keys: &mut Vec<(f32, T)>, plan: &[KeyOffset], delta: f64, result: &mut [(usize, f32)]) {
    for (new, &(time, _, input)) in plan.iter().enumerate() {
        if let Some(input) = input { result[input] = (new, time); }
    }
    if delta != 0.0 && !plan.is_empty() {
        *keys = plan.iter().map(|&(time, index, _)| (time, keys[index].1)).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CurveInterpMode, TimelineKeyCurve};
    use me_base::{Quat, Vec3};

    #[test]
    fn timeline_group_offset_preserves_subframe_spacing_tangents_and_hidden_keys() {
        let mut tl = TimelinePlayer {
            duration: 3.0, translation_keys: vec![(0.125, Vec3::X), (0.625, Vec3::Y), (3.5, Vec3::Z)],
            rotation_keys: vec![(0.875, Quat::IDENTITY)], scale_keys: vec![(1.25, Vec3::ONE)], ..Default::default()
        };
        let incoming = TimelineKeyCurve { in_tangent: [Some(-2.0), None, None], ..Default::default() };
        let outgoing = TimelineKeyCurve { mode: Some(CurveInterpMode::Linear), out_tangent: [None, Some(3.0), None], ..Default::default() };
        assert!(tl.set_key_curve(0, 0, incoming));
        assert!(tl.set_key_curve(0, 1, outgoing));
        assert!(tl.set_key_curve(0, 2, incoming));
        assert!(tl.set_key_curve(2, 0, outgoing));
        let source = tl.clone();
        let keys = [(0, 0, 0.125), (0, 1, 0.625), (1, 0, 0.875), (2, 0, 1.25)];
        assert_eq!(tl.offset_keys(&keys, 0.5), Some(vec![(0, 0.625), (1, 1.125), (0, 1.375), (0, 1.75)]));
        assert_eq!(tl.key_curve(0, 0), Some(incoming));
        assert_eq!(tl.key_curve(0, 1), Some(outgoing));
        assert_eq!(tl.key_curve(0, 2), Some(incoming));
        assert_eq!(tl.key_curve(2, 0), Some(outgoing));
        assert_eq!(tl.translation_keys[2], source.translation_keys[2]);
        assert_eq!(tl.key_curves.position[2], source.key_curves.position[2]);

        let mut tl = source;
        let result = tl.offset_keys(&keys, 10.0).unwrap();
        assert_eq!(result, [(0, 1.875), (1, 2.375), (0, 2.625), (0, 3.0)]);
        assert_eq!(tl.translation_keys[2].0, 3.5);
    }

    #[test]
    fn timeline_group_offset_rejects_precision_loss_and_preserves_saveable_moves() {
        let mut tl = TimelinePlayer {
            duration: 12.0, translation_keys: vec![(1.0, Vec3::X)],
            scale_keys: vec![(0.0, Vec3::ONE), (KEY_EPS, Vec3::splat(2.0)), (13.0, Vec3::splat(3.0))], ..Default::default()
        };
        let curve = TimelineKeyCurve { in_tangent: [None, Some(3.0), None], ..Default::default() };
        assert!(tl.set_key_curve(0, 0, curve));
        assert!(tl.set_key_curve(2, 1, curve));
        assert!(tl.set_key_curve(2, 2, curve));
        tl.validate_asset().unwrap();
        let before = tl.clone();
        let keys = [(0, 0, 1.0), (2, 0, 0.0), (2, 1, KEY_EPS)];
        let rounded_gap = (8.0 + f64::from(KEY_EPS)) as f32 - 8.0;
        assert!(rounded_gap > 0.0 && rounded_gap < KEY_EPS);
        assert_eq!(tl.offset_keys(&keys, 8.0), None);
        assert_eq!(tl, before);

        assert_eq!(tl.offset_keys(&keys, f64::from(KEY_EPS)), Some(vec![(0, 1.00001), (0, KEY_EPS), (1, 2.0 * KEY_EPS)]));
        assert_eq!(tl.scale_keys[1].0 - tl.scale_keys[0].0, KEY_EPS);
        assert_eq!(tl.scale_keys[2], before.scale_keys[2]);
        assert_eq!(tl.key_curve(0, 0), Some(curve));
        assert_eq!(tl.key_curve(2, 1), Some(curve));
        assert_eq!(tl.key_curve(2, 2), Some(curve));
        tl.validate_asset().unwrap();
        let saved: TimelinePlayer = ron::from_str(&ron::to_string(&tl).unwrap()).unwrap();
        assert_eq!(saved, tl);
    }

    #[test]
    fn timeline_group_offset_is_atomic_on_collision_stale_or_duplicate_sources() {
        let mut tl = TimelinePlayer {
            duration: 4.0, translation_keys: vec![(0.0, Vec3::ZERO), (1.0, Vec3::X), (2.0, Vec3::Y), (3.0, Vec3::Z)],
            scale_keys: vec![(0.5, Vec3::ONE)], ..Default::default()
        };
        let before = tl.clone();
        for keys in [[(2, 0, 0.5), (0, 1, 1.0), (0, 2, 2.0)], [(2, 0, 0.5), (0, 1, 1.0), (0, 2, 1.9)], [(2, 0, 0.5), (0, 1, 1.0), (0, 1, 1.0)]] {
            assert!(tl.offset_keys(&keys, 1.0).is_none());
            assert_eq!(tl, before);
        }
        let keys = [(0, 1, 1.0), (0, 2, 2.0)];
        assert!(tl.offset_keys(&keys, 1.0 - 0.5 * f64::from(KEY_EPS)).is_none());
        assert_eq!(tl, before);
    }
}
