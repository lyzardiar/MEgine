//! Fixed-step, state-local events. Pose previews never create a StepEvents sink.

use super::{AnimatorStateMachine, skin_playback::ClockAdvance};
use crate::{ANIMATION_TICKS_3D, AnimationEvent3D, AnimatorStateNode, anim2d::MAX_EVENTS_PER_STEP_PER_PLAYER};
use me_ecs::{Entity, Resource, bevy_ecs};
use bevy_ecs::schedule::SystemSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct SkinPlaybackSet3D;

#[derive(Clone, Debug, PartialEq)]
pub struct SkinEvent3D {
    pub player: Entity,
    pub layer_index: usize,
    pub clip_name: String,
    pub state_name: String,
    pub marker: AnimationEvent3D,
}

/// Only the current fixed step is visible. A consumer may drain it after SkinPlaybackSet3D.
#[derive(Resource, Default)]
pub struct SkinAnimationEvents3D(pub Vec<SkinEvent3D>);

pub(super) struct StepEvents<'a> {
    sink: &'a mut Vec<SkinEvent3D>,
    player: Entity,
    pub layer_index: usize,
    remaining: usize,
}

impl<'a> StepEvents<'a> {
    pub fn new(events: &'a mut SkinAnimationEvents3D, player: Entity) -> Self {
        Self { sink: &mut events.0, player, layer_index: 0, remaining: MAX_EVENTS_PER_STEP_PER_PLAYER }
    }

    fn append(&mut self, node: &AnimatorStateNode, clip: &str, markers: &[AnimationEvent3D]) {
        for marker in markers.iter().take(self.remaining) {
            self.remaining -= 1;
            if marker.slot != 0 || marker.validate(ANIMATION_TICKS_3D).is_err() { continue; }
            self.sink.push(SkinEvent3D { player: self.player, layer_index: self.layer_index, clip_name: clip.to_owned(), state_name: node.name.clone(), marker: marker.clone() });
        }
    }

    pub fn head(&mut self, node: &AnimatorStateNode, animator: &AnimatorStateMachine, reverse: bool) {
        self.head_clip(node, animator.effective_clip_name(), animator.effective_duration(), reverse);
    }

    pub fn head_clip(&mut self, node: &AnimatorStateNode, clip: &str, duration: f32, reverse: bool) {
        let markers = &node.events_3d;
        if markers.is_empty() || self.remaining == 0 || duration <= 0.0 { return; }
        let tick = if reverse { ANIMATION_TICKS_3D } else { 0 };
        let start = markers.partition_point(|event| event.tick < tick);
        let end = markers.partition_point(|event| event.tick <= tick);
        self.append(node, clip, &markers[start..end]);
    }

    /// Start-exclusive, end-inclusive. Preserve author order for ties in both directions.
    fn range(&mut self, node: &AnimatorStateNode, clip: &str, from: f64, to: f64) {
        let markers = &node.events_3d;
        if from <= to {
            let start = markers.partition_point(|event| f64::from(event.tick) <= from);
            let end = markers.partition_point(|event| f64::from(event.tick) <= to);
            self.append(node, clip, &markers[start..end]);
        } else {
            let low = markers.partition_point(|event| f64::from(event.tick) < to);
            let mut end = markers.partition_point(|event| f64::from(event.tick) < from);
            while end > low && self.remaining > 0 {
                let tick = markers[end - 1].tick;
                let start = low + markers[low..end].partition_point(|event| event.tick < tick);
                self.append(node, clip, &markers[start..end]);
                end = start;
            }
        }
    }

    pub fn sweep(&mut self, node: &AnimatorStateNode, animator: &AnimatorStateMachine, interval: ClockAdvance, reverse: bool, initial: bool, exiting: bool) {
        self.sweep_clip(node, animator.effective_clip_name(), animator.effective_duration(), interval, reverse, initial, exiting);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sweep_clip(&mut self, node: &AnimatorStateNode, clip: &str, duration: f32, interval: ClockAdvance, reverse: bool, initial: bool, exiting: bool) {
        if node.events_3d.is_empty() || self.remaining == 0 { return; }
        let duration = f64::from(duration);
        if duration <= 0.0 { return; }
        let ticks = f64::from(ANIMATION_TICKS_3D);
        let phase = |time: f64| {
            let tick = (time / duration).clamp(0.0, 1.0) * ticks;
            if (tick - tick.round()).abs() < 1e-8 { tick.round() } else { tick }
        };
        let (head, tail) = if reverse { (ticks, 0.0) } else { (0.0, ticks) };
        let mut from = phase(interval.start);
        let to = phase(interval.end);
        if initial && from == head { self.head_clip(node, clip, duration as f32, reverse); }
        if !interval.crossed_loop {
            self.range(node, clip, from, to);
            return;
        }
        // Reverse at exactly zero counts as a crossing, even though div_euclid returns zero.
        let exact_reverse = reverse && interval.end == 0.0;
        let crossings = (interval.wraps.abs() as usize).saturating_add(usize::from(exact_reverse));
        for i in 0..crossings.min(MAX_EVENTS_PER_STEP_PER_PLAYER + 1) {
            self.range(node, clip, from, tail);
            if self.remaining == 0 { return; }
            let terminal = i + 1 == crossings && interval.end == 0.0;
            if !terminal || !exiting { self.head_clip(node, clip, duration as f32, reverse); }
            if terminal || self.remaining == 0 { return; }
            from = head;
        }
        self.range(node, clip, from, to);
    }
}
