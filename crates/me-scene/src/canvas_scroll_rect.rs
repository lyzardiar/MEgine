//! Authored Canvas ScrollRect data split out of `canvas_controls.rs`.

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding};
use bevy_ecs::prelude::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScrollMovementType {
    #[default]
    Clamped,
    Elastic,
    Unrestricted,
}

pub type ScrollRect = ScrollRectData<RuntimeCanvasEntityBinding>;
pub type SerializedScrollRect = ScrollRectData<CanvasEntityBinding>;

fn default_elasticity() -> f32 { 0.1 }
fn default_true() -> bool { true }
fn default_deceleration_rate() -> f32 { 0.135 }

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct ScrollRectData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub viewport: B,
    pub content: B,
    pub horizontal: bool,
    pub vertical: bool,
    pub movement_type: ScrollMovementType,
    #[serde(default = "default_elasticity")]
    pub elasticity: f32,
    #[serde(default = "default_true")]
    pub inertia: bool,
    #[serde(default = "default_deceleration_rate")]
    pub deceleration_rate: f32,
    pub scroll_sensitivity: f32,
    pub drag_threshold_px: f32,
    pub normalized_position: [f32; 2],
}

impl<B: Default + Send + Sync + 'static> Default for ScrollRectData<B> {
    fn default() -> Self {
        Self {
            enabled: true,
            viewport: B::default(),
            content: B::default(),
            horizontal: false,
            vertical: true,
            movement_type: ScrollMovementType::Clamped,
            elasticity: default_elasticity(),
            inertia: true,
            deceleration_rate: default_deceleration_rate(),
            scroll_sensitivity: 24.0,
            drag_threshold_px: 6.0,
            normalized_position: [0.0, 1.0],
        }
    }
}

impl<B: Send + Sync + 'static> ScrollRectData<B> {
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> ScrollRectData<T> {
        let Self {
            enabled, viewport, content, horizontal, vertical, movement_type,
            elasticity, inertia, deceleration_rate, scroll_sensitivity, drag_threshold_px, normalized_position,
        } = self;
        ScrollRectData {
            enabled, viewport: map(viewport), content: map(content), horizontal, vertical, movement_type,
            elasticity, inertia, deceleration_rate, scroll_sensitivity, drag_threshold_px, normalized_position,
        }
    }
}
