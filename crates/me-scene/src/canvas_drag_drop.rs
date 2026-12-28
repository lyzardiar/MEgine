//! Authored drag/drop components and their runtime and archive binding forms.

use bevy_ecs::prelude::Component;
pub use me_base::drag_drop::{DragPreviewMode, DragScrollConflictPolicy};
use me_base::drag_drop::{DEFAULT_DRAG_CHANNEL, DEFAULT_PREVIEW_ALPHA, DROP_ACCEPT_COLOR, DROP_DISABLED_COLOR, DROP_NORMAL_COLOR, DROP_REJECT_COLOR,
    normalize_accepted_channels, normalize_channel, normalize_drag_threshold, normalize_payload_tag, normalize_preview_alpha, normalize_preview_offset};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding, normalize_state_color};

fn default_true() -> bool { true }
fn default_one() -> f32 { 1.0 }
fn default_dragging_alpha() -> f32 { 0.5 }

fn normalize_action_alpha(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0).max(0.0) } else { fallback }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(bound(deserialize = "B: Deserialize<'de> + Default"))]
pub enum DragSourceBindingData<B: Send + Sync + 'static> {
    #[default]
    None,
    SetText { #[serde(default)] target: B, #[serde(default)] template: String },
    SetEntityActive { #[serde(default)] target: B, #[serde(default = "default_true")] active_while_dragging: bool },
    SetCanvasGroupAlpha { #[serde(default)] target: B, #[serde(default = "default_dragging_alpha")] dragging_alpha: f32, #[serde(default = "default_one")] idle_alpha: f32 },
    ScriptCallback { #[serde(default)] target: B, #[serde(default)] fn_name: String },
}

impl<B: Send + Sync + 'static> DragSourceBindingData<B> {
    pub fn target_mut(&mut self) -> Option<&mut B> {
        match self {
            Self::None => None,
            Self::SetText { target, .. } | Self::SetEntityActive { target, .. } | Self::SetCanvasGroupAlpha { target, .. } | Self::ScriptCallback { target, .. } => Some(target),
        }
    }

    pub fn target(&self) -> Option<&B> {
        match self {
            Self::None => None,
            Self::SetText { target, .. } | Self::SetEntityActive { target, .. } | Self::SetCanvasGroupAlpha { target, .. } | Self::ScriptCallback { target, .. } => Some(target),
        }
    }

    fn map_bindings<T: Send + Sync + 'static>(self, map: impl FnOnce(B) -> T) -> DragSourceBindingData<T> {
        match self {
            Self::None => DragSourceBindingData::None,
            Self::SetText { target, template } => DragSourceBindingData::SetText { target: map(target), template },
            Self::SetEntityActive { target, active_while_dragging } => DragSourceBindingData::SetEntityActive { target: map(target), active_while_dragging },
            Self::SetCanvasGroupAlpha { target, dragging_alpha, idle_alpha } => DragSourceBindingData::SetCanvasGroupAlpha { target: map(target), dragging_alpha, idle_alpha },
            Self::ScriptCallback { target, fn_name } => DragSourceBindingData::ScriptCallback { target: map(target), fn_name },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(bound(deserialize = "B: Deserialize<'de> + Default"))]
pub enum DropZoneBindingData<B: Send + Sync + 'static> {
    #[default]
    None,
    SyncPayloadText { #[serde(default)] target: B, #[serde(default)] template: String },
    SwapOrCopySprite { #[serde(default)] swap_with_source: bool },
    ReparentSourceToZone { #[serde(default)] target_parent: B, #[serde(default = "default_true")] reset_anchored_position: bool },
    SetEntityActive { #[serde(default)] target: B, #[serde(default = "default_true")] active_on_drop: bool },
    ScriptCallback { #[serde(default)] target: B, #[serde(default)] fn_name: String },
}

impl<B: Send + Sync + 'static> DropZoneBindingData<B> {
    pub fn target_mut(&mut self) -> Option<&mut B> {
        match self {
            Self::None | Self::SwapOrCopySprite { .. } => None,
            Self::SyncPayloadText { target, .. } | Self::SetEntityActive { target, .. } | Self::ScriptCallback { target, .. } => Some(target),
            Self::ReparentSourceToZone { target_parent, .. } => Some(target_parent),
        }
    }

    pub fn target(&self) -> Option<&B> {
        match self {
            Self::None | Self::SwapOrCopySprite { .. } => None,
            Self::SyncPayloadText { target, .. } | Self::SetEntityActive { target, .. } | Self::ScriptCallback { target, .. } => Some(target),
            Self::ReparentSourceToZone { target_parent, .. } => Some(target_parent),
        }
    }

    fn map_bindings<T: Send + Sync + 'static>(self, map: impl FnOnce(B) -> T) -> DropZoneBindingData<T> {
        match self {
            Self::None => DropZoneBindingData::None,
            Self::SyncPayloadText { target, template } => DropZoneBindingData::SyncPayloadText { target: map(target), template },
            Self::SwapOrCopySprite { swap_with_source } => DropZoneBindingData::SwapOrCopySprite { swap_with_source },
            Self::ReparentSourceToZone { target_parent, reset_anchored_position } => DropZoneBindingData::ReparentSourceToZone { target_parent: map(target_parent), reset_anchored_position },
            Self::SetEntityActive { target, active_on_drop } => DropZoneBindingData::SetEntityActive { target: map(target), active_on_drop },
            Self::ScriptCallback { target, fn_name } => DropZoneBindingData::ScriptCallback { target: map(target), fn_name },
        }
    }
}

pub type UiDragSource = UiDragSourceData<RuntimeCanvasEntityBinding>;
pub type SerializedUiDragSource = UiDragSourceData<CanvasEntityBinding>;
pub type DragSourceBinding = DragSourceBindingData<RuntimeCanvasEntityBinding>;
pub type SerializedDragSourceBinding = DragSourceBindingData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiDragSourceData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub interactable: bool,
    pub channel: String,
    pub payload_tag: String,
    pub payload_quantity: u32,
    pub drag_threshold_px: Option<f32>,
    pub scroll_conflict_policy: DragScrollConflictPolicy,
    pub preview_mode: DragPreviewMode,
    pub preview_entity: B,
    pub preview_alpha: f32,
    pub preview_offset: [f32; 2],
    pub on_drag_event: DragSourceBindingData<B>,
}

impl<B: Default + Send + Sync + 'static> Default for UiDragSourceData<B> {
    fn default() -> Self {
        Self {
            enabled: true, interactable: true, channel: DEFAULT_DRAG_CHANNEL.into(), payload_tag: String::new(), payload_quantity: 1,
            drag_threshold_px: None, scroll_conflict_policy: DragScrollConflictPolicy::default(), preview_mode: DragPreviewMode::default(),
            preview_entity: B::default(), preview_alpha: DEFAULT_PREVIEW_ALPHA, preview_offset: [0.0; 2], on_drag_event: DragSourceBindingData::None,
        }
    }
}

impl<B: Send + Sync + 'static> UiDragSourceData<B> {
    pub fn normalize_values(&mut self) {
        let channel = normalize_channel(&self.channel).trim_end();
        if channel != self.channel { self.channel = channel.into(); }
        normalize_payload_tag(&mut self.payload_tag);
        self.drag_threshold_px = normalize_drag_threshold(self.drag_threshold_px);
        self.preview_alpha = normalize_preview_alpha(self.preview_alpha);
        self.preview_offset = normalize_preview_offset(self.preview_offset);
        if let DragSourceBindingData::SetCanvasGroupAlpha { dragging_alpha, idle_alpha, .. } = &mut self.on_drag_event {
            *dragging_alpha = normalize_action_alpha(*dragging_alpha, default_dragging_alpha());
            *idle_alpha = normalize_action_alpha(*idle_alpha, default_one());
        }
    }

    pub fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiDragSourceData<T> {
        UiDragSourceData {
            enabled: self.enabled, interactable: self.interactable, channel: self.channel, payload_tag: self.payload_tag,
            payload_quantity: self.payload_quantity, drag_threshold_px: self.drag_threshold_px, scroll_conflict_policy: self.scroll_conflict_policy,
            preview_mode: self.preview_mode, preview_entity: map(self.preview_entity), preview_alpha: self.preview_alpha,
            preview_offset: self.preview_offset, on_drag_event: self.on_drag_event.map_bindings(map),
        }
    }
}

pub type UiDropZone = UiDropZoneData<RuntimeCanvasEntityBinding>;
pub type SerializedUiDropZone = UiDropZoneData<CanvasEntityBinding>;
pub type DropZoneBinding = DropZoneBindingData<RuntimeCanvasEntityBinding>;
pub type SerializedDropZoneBinding = DropZoneBindingData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiDropZoneData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub interactable: bool,
    pub accepted_channels: Vec<String>,
    pub allow_self_drop: bool,
    pub target_graphic: B,
    pub normal_color: [f32; 4],
    pub hover_accept_color: [f32; 4],
    pub hover_reject_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_drop_event: DropZoneBindingData<B>,
}

impl<B: Default + Send + Sync + 'static> Default for UiDropZoneData<B> {
    fn default() -> Self {
        Self {
            enabled: true, interactable: true, accepted_channels: Vec::new(), allow_self_drop: false, target_graphic: B::default(),
            normal_color: DROP_NORMAL_COLOR, hover_accept_color: DROP_ACCEPT_COLOR, hover_reject_color: DROP_REJECT_COLOR,
            disabled_color: DROP_DISABLED_COLOR, on_drop_event: DropZoneBindingData::None,
        }
    }
}

impl<B: Send + Sync + 'static> UiDropZoneData<B> {
    pub fn normalize_values(&mut self) {
        // A byte limit can expose trailing whitespace before a channel is compared or saved.
        for channel in self.accepted_channels.iter_mut().filter(|channel| channel.len() > 64 && !channel.trim().is_empty()) {
            let normalized = normalize_channel(channel).trim_end();
            if normalized != channel.as_str() { *channel = normalized.into(); }
        }
        normalize_accepted_channels(&mut self.accepted_channels);
        self.normal_color = normalize_state_color(self.normal_color, DROP_NORMAL_COLOR);
        self.hover_accept_color = normalize_state_color(self.hover_accept_color, DROP_ACCEPT_COLOR);
        self.hover_reject_color = normalize_state_color(self.hover_reject_color, DROP_REJECT_COLOR);
        self.disabled_color = normalize_state_color(self.disabled_color, DROP_DISABLED_COLOR);
    }

    pub fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiDropZoneData<T> {
        UiDropZoneData {
            enabled: self.enabled, interactable: self.interactable, accepted_channels: self.accepted_channels, allow_self_drop: self.allow_self_drop,
            target_graphic: map(self.target_graphic), normal_color: self.normal_color, hover_accept_color: self.hover_accept_color,
            hover_reject_color: self.hover_reject_color, disabled_color: self.disabled_color, on_drop_event: self.on_drop_event.map_bindings(map),
        }
    }
}
