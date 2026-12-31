//! Canvas safe-area and tooltip authoring components.

use bevy_ecs::component::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

use crate::RectTransform;

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiSafeArea {
    pub enabled: bool,
    pub apply_left: bool,
    pub apply_right: bool,
    pub apply_top: bool,
    pub apply_bottom: bool,
}

impl Default for UiSafeArea {
    fn default() -> Self {
        Self { enabled: true, apply_left: true, apply_right: true, apply_top: true, apply_bottom: true }
    }
}

pub type SerializedUiSafeArea = UiSafeArea;
pub const DEFAULT_TOOLTIP_DELAY_MS: u32 = 500;
pub const MAX_TOOLTIP_DELAY_MS: u32 = 60_000;
pub const MAX_TOOLTIP_TEXT_BYTES: usize = 4096;
pub const DEFAULT_TOOLTIP_MAX_WIDTH: f32 = 320.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum TooltipAnchorMode {
    #[default]
    CursorOffset,
    TargetEdge,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum TooltipPlacementSide {
    #[default]
    Bottom,
    Top,
    Right,
    Left,
}

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiTooltipTrigger {
    pub enabled: bool,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<u32>,
    pub anchor_mode: TooltipAnchorMode,
    pub preferred_side: TooltipPlacementSide,
    pub offset: [f32; 2],
    pub follow_cursor: bool,
    pub max_width: f32,
    pub show_when_disabled: bool,
}

impl Default for UiTooltipTrigger {
    fn default() -> Self {
        Self { enabled: true, text: String::new(), delay_ms: None, anchor_mode: TooltipAnchorMode::CursorOffset,
            preferred_side: TooltipPlacementSide::Bottom, offset: [16.0, 20.0], follow_cursor: false,
            max_width: DEFAULT_TOOLTIP_MAX_WIDTH, show_when_disabled: true }
    }
}

impl UiTooltipTrigger {
    pub fn text(&self) -> &str { &self.text[..self.text.floor_char_boundary(MAX_TOOLTIP_TEXT_BYTES)] }
    pub fn delay_ms(&self) -> u32 { self.delay_ms.unwrap_or(DEFAULT_TOOLTIP_DELAY_MS).min(MAX_TOOLTIP_DELAY_MS) }
    pub fn width(&self) -> f32 { finite_clamped(self.max_width, DEFAULT_TOOLTIP_MAX_WIDTH, 64.0, 2048.0) }
    pub fn offset(&self) -> [f32; 2] {
        std::array::from_fn(|axis| finite_clamped(self.offset[axis], [16.0, 20.0][axis], 0.0, 512.0))
    }
    pub fn normalize(&mut self) {
        self.text.truncate(self.text.floor_char_boundary(MAX_TOOLTIP_TEXT_BYTES));
        self.delay_ms = self.delay_ms.map(|value| value.min(MAX_TOOLTIP_DELAY_MS));
        self.max_width = self.width();
        self.offset = self.offset();
    }
}

fn finite_clamped(value: f32, fallback: f32, min: f32, max: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { fallback }
}
