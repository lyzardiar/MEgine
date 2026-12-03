//! Weight prediction in Rig reference pixels, independent of event cadence.
use me_asset::{BoneWeight2D, SkinVertex2D};
use me_base::Vec2;
use serde::Serialize;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Settings {
    pub remove: bool,
    pub radius: f32,
    pub strength: f32,
}

impl Default for Settings {
    fn default() -> Self { Self { remove: false, radius: 8.0, strength: 0.5 } }
}

#[derive(Clone, Serialize)]
pub(super) struct Vertex {
    pub index: usize,
    pub pos_px: [f32; 2],
    pub distance: Option<f32>,
    pub alpha: f32,
    #[serde(serialize_with = "slots")]
    pub before: [BoneWeight2D; 4],
    #[serde(serialize_with = "slots")]
    pub after: [BoneWeight2D; 4],
    pub changed: bool,
}

fn slots<S: serde::Serializer>(weights: &[BoneWeight2D; 4], serializer: S) -> Result<S::Ok, S::Error> {
    weights.map(|w| (w.joint_id, w.weight)).serialize(serializer)
}

impl Vertex {
    pub fn new(index: usize, vertex: &SkinVertex2D) -> Self {
        Self { index, pos_px: vertex.pos_px, distance: None, alpha: 0.0, before: vertex.influences, after: vertex.influences, changed: false }
    }

    pub fn extend(&mut self, from: Vec2, to: Vec2, joint: u32, settings: Settings) {
        let distance = segment_distance(Vec2::from_array(self.pos_px), from, to);
        if self.distance.is_some_and(|old| old <= distance) { return; }
        self.distance = Some(distance);
        self.alpha = settings.strength * (1.0 - distance / settings.radius).max(0.0);
        self.after = adjust(self.pos_px, self.before, joint, settings.remove, self.alpha);
        self.changed = self.before != self.after;
    }
}

pub(super) fn segment_distance(point: Vec2, from: Vec2, to: Vec2) -> f32 {
    let offset = (point - from).as_dvec2();
    let delta = (to - from).as_dvec2();
    let length = delta.length_squared();
    let t = if length == 0.0 { 0.0 } else { (offset.dot(delta) / length).clamp(0.0, 1.0) };
    (offset - delta * t).length() as f32
}

pub(super) fn target_weight(slots: &[BoneWeight2D; 4], joint: u32) -> f32 {
    slots.iter().find(|slot| slot.joint_id == joint).map_or(0.0, |slot| slot.weight)
}

fn adjust(pos_px: [f32; 2], before: [BoneWeight2D; 4], joint: u32, remove: bool, alpha: f32) -> [BoneWeight2D; 4] {
    if alpha == 0.0 { return before; }
    let target = before.iter().position(|slot| slot.joint_id == joint);
    let t = f64::from(target_weight(&before, joint)).min(1.0);
    if remove && (target.is_none() || before.iter().filter(|slot| slot.weight > 0.0).count() == 1) { return before; }
    let a = f64::from(alpha);
    let next = if remove { t * (1.0 - a) } else { t + (1.0 - t) * a };
    if next as f32 == t as f32 { return before; }

    let mut after = before;
    let slot = target.or_else(|| after.iter().position(|slot| slot.weight == 0.0)).unwrap_or_else(|| {
        after.iter().enumerate().min_by(|(_, a), (_, b)| a.weight.total_cmp(&b.weight).then_with(|| b.joint_id.cmp(&a.joint_id))).unwrap().0
    });
    after[slot] = BoneWeight2D::default();
    let others: f64 = after.iter().map(|slot| f64::from(slot.weight)).sum();
    if others > 0.0 {
        for influence in &mut after { influence.weight = (f64::from(influence.weight) / others * (1.0 - next)) as f32; }
    }
    after[slot] = BoneWeight2D { joint_id: joint, weight: next as f32 };
    let mut vertex = SkinVertex2D { pos_px, uv_norm: None, influences: after };
    vertex.canonicalize_influences();
    vertex.influences
}

#[cfg(test)]
mod tests {
    use super::*;

    fn weights(values: [(u32, f32); 4]) -> [BoneWeight2D; 4] {
        values.map(|(joint_id, weight)| BoneWeight2D { joint_id, weight })
    }

    #[test]
    fn weight_brush_four_slots_and_reduction() {
        let full = weights([(1, 0.4), (2, 0.3), (3, 0.15), (4, 0.15)]);
        let after = adjust([0.0; 2], full, 5, false, 0.5);
        assert_eq!(after.map(|slot| slot.joint_id), [1, 2, 3, 5]);
        for (slot, expected) in after.iter().zip([4.0 / 17.0, 3.0 / 17.0, 1.5 / 17.0, 0.5]) {
            assert!((slot.weight - expected).abs() <= 1e-6);
        }
        let dual = weights([(1, 0.5), (2, 0.5), (0, 0.0), (0, 0.0)]);
        assert_eq!(adjust([0.0; 2], dual, 2, true, 0.5), weights([(1, 0.75), (2, 0.25), (0, 0.0), (0, 0.0)]));
        let single = weights([(1, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]);
        assert_eq!(adjust([0.0; 2], single, 1, true, 1.0), single);
    }

    #[test]
    fn weight_brush_path_sampling() {
        let vertex = SkinVertex2D { pos_px: [4.0, 2.0], uv_norm: None, influences: weights([(1, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)]) };
        let mut single = Vertex::new(0, &vertex);
        single.extend(Vec2::ZERO, Vec2::new(8.0, 0.0), 2, Settings::default());
        let mut sampled = Vertex::new(0, &vertex);
        for [a, b] in [[0.0, 1.0], [1.0, 1.0], [1.0, 5.0], [5.0, 8.0], [8.0, 0.0]] {
            sampled.extend(Vec2::new(a, 0.0), Vec2::new(b, 0.0), 2, Settings::default());
        }
        assert_eq!(single.distance, Some(2.0));
        assert_eq!(single.distance, sampled.distance);
        assert_eq!(single.after, sampled.after);
    }
}
