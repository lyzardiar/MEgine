//! Canvas drag-and-drop authoring values and physical-pixel arbitration.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

pub const DEFAULT_DRAG_THRESHOLD_PX: f32 = 6.0;
pub const MAX_DRAG_THRESHOLD_PX: f32 = 256.0;
pub const DEFAULT_DRAG_CHANNEL: &str = "default";
pub const DEFAULT_PREVIEW_ALPHA: f32 = 0.75;
pub const MAX_DRAG_PREVIEW_GRAPHICS: usize = 16;
pub const DROP_NORMAL_COLOR: [f32; 4] = [1.0; 4];
pub const DROP_ACCEPT_COLOR: [f32; 4] = [0.72, 1.0, 0.78, 1.0];
pub const DROP_REJECT_COLOR: [f32; 4] = [1.0, 0.68, 0.68, 1.0];
pub const DROP_DISABLED_COLOR: [f32; 4] = [0.55, 0.55, 0.58, 0.65];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum DragScrollConflictPolicy {
    #[default]
    SourceWins,
    AxisSplit,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum DragPreviewMode {
    None,
    #[default]
    CloneSourceGraphic,
    CustomEntity,
}

pub fn normalize_channel(channel: &str) -> &str {
    let channel = truncate(channel.trim(), 64);
    if channel.is_empty() { DEFAULT_DRAG_CHANNEL } else { channel }
}

pub fn normalize_payload_tag(tag: &mut String) { tag.truncate(tag.floor_char_boundary(256)); }

fn truncate(value: &str, bytes: usize) -> &str { &value[..value.floor_char_boundary(bytes)] }

pub fn normalize_accepted_channels(channels: &mut Vec<String>) {
    let mut result = Vec::new();
    for channel in channels.iter() {
        let channel = truncate(channel.trim(), 64);
        if !channel.is_empty() && !result.iter().any(|entry| entry == channel) { result.push(channel.to_owned()); }
        if result.len() == 32 { break; }
    }
    if !channels.is_empty() && result.is_empty() { result.push(DEFAULT_DRAG_CHANNEL.into()); }
    *channels = result;
}

pub fn normalize_drag_threshold(value: Option<f32>) -> Option<f32> {
    value.filter(|value| value.is_finite()).map(|value| value.max(0.0).min(MAX_DRAG_THRESHOLD_PX))
}

pub fn normalize_preview_alpha(value: f32) -> f32 {
    if value.is_finite() { value.max(0.0).min(1.0) } else { DEFAULT_PREVIEW_ALPHA }
}

pub fn normalize_preview_offset(offset: [f32; 2]) -> [f32; 2] {
    offset.map(|value| if value.is_finite() { value } else { 0.0 })
}

pub fn crosses_drag_threshold([dx, dy]: [f32; 2], threshold: f32) -> bool {
    dx.is_finite() && dy.is_finite() && dx.hypot(dy) >= threshold
}

/// None keeps the competition pending. A resolved decision stays locked for this press.
pub fn axis_split_scroll_wins(delta: [f32; 2], source_threshold: f32, scroll_threshold: f32, horizontal: bool, vertical: bool) -> Option<bool> {
    if horizontal == vertical { return crosses_drag_threshold(delta, source_threshold).then_some(false); }
    if !crosses_drag_threshold(delta, source_threshold.min(scroll_threshold)) { return None; }
    let horizontal_motion = delta[0].abs() >= delta[1].abs();
    Some(horizontal == horizontal_motion)
}
