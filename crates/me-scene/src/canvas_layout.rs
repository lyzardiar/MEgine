//! Authoring data for mutually exclusive Canvas layout groups and optional child overrides.

use crate::RectTransform;
use me_ecs::Component;
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct LayoutPadding {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum LayoutAlignment {
    #[default]
    UpperLeft,
    UpperCenter,
    UpperRight,
    MiddleLeft,
    MiddleCenter,
    MiddleRight,
    LowerLeft,
    LowerCenter,
    LowerRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct LinearLayout {
    pub spacing: f32,
    pub reverse_arrangement: bool,
    pub child_control_width: bool,
    pub child_control_height: bool,
    pub child_force_expand_width: bool,
    pub child_force_expand_height: bool,
}

impl Default for LinearLayout {
    fn default() -> Self {
        Self {
            spacing: 0.0, reverse_arrangement: false, child_control_width: true, child_control_height: true,
            child_force_expand_width: false, child_force_expand_height: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum GridStartCorner {
    #[default]
    UpperLeft,
    UpperRight,
    LowerLeft,
    LowerRight,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum GridStartAxis {
    #[default]
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum GridConstraint {
    #[default]
    Flexible,
    FixedColumnCount(u32),
    FixedRowCount(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct GridLayout {
    pub cell_size: [f32; 2],
    pub spacing: [f32; 2],
    pub start_corner: GridStartCorner,
    pub start_axis: GridStartAxis,
    pub constraint: GridConstraint,
}

impl Default for GridLayout {
    fn default() -> Self {
        Self {
            cell_size: [100.0; 2], spacing: [0.0; 2], start_corner: GridStartCorner::UpperLeft,
            start_axis: GridStartAxis::Horizontal, constraint: GridConstraint::Flexible,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum LayoutGroupKind {
    Horizontal(LinearLayout),
    Vertical(LinearLayout),
    Grid(GridLayout),
}

impl LayoutGroupKind {
    /// Configured child size control in width, height order.
    pub fn control_axes(self) -> [bool; 2] {
        match self {
            Self::Horizontal(linear) | Self::Vertical(linear) => [linear.child_control_width, linear.child_control_height],
            Self::Grid(_) => [true, true],
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiLayoutGroup {
    pub enabled: bool,
    pub padding: LayoutPadding,
    pub child_alignment: LayoutAlignment,
    pub kind: LayoutGroupKind,
}

impl Default for UiLayoutGroup {
    fn default() -> Self {
        Self { enabled: true, padding: LayoutPadding::default(), child_alignment: LayoutAlignment::UpperLeft, kind: LayoutGroupKind::Horizontal(LinearLayout::default()) }
    }
}

fn default_layout_priority() -> i32 { 1 }

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct UiLayoutElement {
    pub ignore_layout: bool,
    pub min_width: Option<f32>,
    pub min_height: Option<f32>,
    pub preferred_width: Option<f32>,
    pub preferred_height: Option<f32>,
    pub flexible_width: Option<f32>,
    pub flexible_height: Option<f32>,
    #[serde(default = "default_layout_priority")]
    pub layout_priority: i32,
}

impl Default for UiLayoutElement {
    fn default() -> Self {
        Self {
            ignore_layout: false,
            min_width: None,
            min_height: None,
            preferred_width: None,
            preferred_height: None,
            flexible_width: None,
            flexible_height: None,
            layout_priority: default_layout_priority(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ContentFitMode {
    #[default]
    Unconstrained,
    MinSize,
    PreferredSize,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct ContentSizeFitter {
    pub enabled: bool,
    pub horizontal_fit: ContentFitMode,
    pub vertical_fit: ContentFitMode,
}

impl Default for ContentSizeFitter {
    fn default() -> Self {
        Self { enabled: true, horizontal_fit: ContentFitMode::Unconstrained, vertical_fit: ContentFitMode::Unconstrained }
    }
}

impl ContentSizeFitter {
    pub fn modes(self) -> [ContentFitMode; 2] {
        if self.enabled { [self.horizontal_fit, self.vertical_fit] } else { [ContentFitMode::Unconstrained; 2] }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum AspectRatioFitMode {
    #[default]
    None,
    WidthControlsHeight,
    HeightControlsWidth,
    FitInParent,
    EnvelopeParent,
}

#[derive(Component, Clone, Copy, Debug, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct AspectRatioFitter {
    pub mode: AspectRatioFitMode,
    /// Authored local width divided by height.
    pub aspect_ratio: f32,
}

impl PartialEq for AspectRatioFitter {
    fn eq(&self, other: &Self) -> bool {
        self.mode == other.mode && self.aspect_ratio.to_bits() == other.aspect_ratio.to_bits()
    }
}

impl Default for AspectRatioFitter {
    fn default() -> Self {
        Self { mode: AspectRatioFitMode::None, aspect_ratio: 1.0 }
    }
}

impl AspectRatioFitter {
    /// Reads the ratio for layout without changing a value loaded from an archive.
    pub fn validated_ratio(self) -> Option<f64> {
        (self.aspect_ratio.is_finite() && self.aspect_ratio > 0.0).then_some(f64::from(self.aspect_ratio))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aspect_ratio_fitter_defaults_and_preserves_raw_values_in_codecs() {
        let default = ron::from_str::<AspectRatioFitter>("()").unwrap();
        assert_eq!(default, AspectRatioFitter { mode: AspectRatioFitMode::None, aspect_ratio: 1.0 });
        assert_eq!(default.validated_ratio(), Some(1.0));
        for aspect_ratio in [f32::from_bits(1), f32::MAX] {
            assert_eq!(AspectRatioFitter { aspect_ratio, ..default }.validated_ratio(), Some(f64::from(aspect_ratio)));
        }

        let raw = ron::from_str::<AspectRatioFitter>("(mode: EnvelopeParent, aspect_ratio: -2.0)").unwrap();
        assert_eq!(raw, AspectRatioFitter { mode: AspectRatioFitMode::EnvelopeParent, aspect_ratio: -2.0 });
        assert_eq!(raw.validated_ratio(), None);
        let raw = AspectRatioFitter { aspect_ratio: f32::from_bits(0x7fc0_1234), ..raw };
        let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&raw).unwrap();
        let restored = rkyv::from_bytes::<AspectRatioFitter, rkyv::rancor::Error>(&bytes).unwrap();
        assert_eq!(restored.mode, raw.mode);
        assert_eq!(restored.aspect_ratio.to_bits(), raw.aspect_ratio.to_bits());
        assert_eq!(restored.validated_ratio(), None);
    }
}
