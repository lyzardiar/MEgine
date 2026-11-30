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

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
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
