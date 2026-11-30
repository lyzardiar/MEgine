//! Connect scene layout components to the pure solver in parent-local Canvas units.

use bevy_ecs::prelude::*;
use me_scene::{LayoutAlignment, LayoutGroupKind, RectTransform, UiLayoutElement, UiLayoutGroup};
use me_ui::auto_layout::{self as math, LayoutConfig, LayoutKind};
use me_ui::rect_layout::CanvasRect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutDriver {
    pub parent: Entity,
    /// Width and height control. A driver always controls anchors and position.
    pub control_axes: [bool; 2],
    /// Zero-based index among participating siblings, in hierarchy order.
    pub slot_index: usize,
    pub slot_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutGroupInfo {
    /// Both rectangles are in the container's Y-up local coordinates.
    pub inner: CanvasRect,
    pub content: CanvasRect,
    /// Actual occupied columns and rows.
    pub grid: Option<[usize; 2]>,
    pub participating: usize,
    pub skipped: usize,
    pub inactive: usize,
    pub ignored: usize,
    pub overflow: bool,
    /// The container's children are subject to a clip on this node or an ancestor.
    pub clipped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutElementFallback {
    pub min: [f32; 2],
    pub preferred: [f32; 2],
    pub flexible: [f32; 2],
    /// Min and preferred came from an enabled group on this entity.
    pub measured: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutDiagnostic {
    pub view_id: u64,
    pub canvas: Entity,
    pub entity: Entity,
    pub field: &'static str,
    pub clamped_to: u8,
}

pub(crate) fn enabled_group(world: &World, entity: Entity) -> Option<&UiLayoutGroup> {
    world.get::<UiLayoutGroup>(entity).filter(|group| group.enabled && world.get::<RectTransform>(entity).is_some())
}

pub(crate) fn authored_preferred_size(rect: &RectTransform) -> [f32; 2] {
    rect.size_delta.map(|size| if size.is_finite() { size.max(0.0) } else { 0.0 })
}

pub(crate) fn group_flex(group: &UiLayoutGroup) -> [f32; 2] {
    match group.kind {
        LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) => [
            f32::from(u8::from(linear.child_control_width && linear.child_force_expand_width)),
            f32::from(u8::from(linear.child_control_height && linear.child_force_expand_height)),
        ],
        LayoutGroupKind::Grid(_) => [0.0; 2],
    }
}

#[derive(Clone, Copy)]
pub(crate) struct LayoutOverrides {
    pub min: [Option<f32>; 2],
    pub preferred: [Option<f32>; 2],
    pub flexible: [Option<f32>; 2],
}

pub(crate) fn layout_overrides(element: UiLayoutElement, warn: &mut impl FnMut(&'static str, u8)) -> LayoutOverrides {
    let mut value = |value: Option<f32>, field| value.map(|value| bounded(value, field, 0, warn));
    LayoutOverrides {
        min: [value(element.min_width, "min_width"), value(element.min_height, "min_height")],
        preferred: [value(element.preferred_width, "preferred_width"), value(element.preferred_height, "preferred_height")],
        flexible: [value(element.flexible_width, "flexible_width"), value(element.flexible_height, "flexible_height")],
    }
}

fn bounded(value: f32, field: &'static str, replacement: u8, warn: &mut impl FnMut(&'static str, u8)) -> f32 {
    if value.is_finite() && (value > 0.0 || (replacement == 0 && value == 0.0)) { return value; }
    warn(field, replacement);
    f32::from(replacement)
}

pub(crate) fn layout_config(group: &UiLayoutGroup, warn: &mut impl FnMut(&'static str, u8)) -> LayoutConfig {
    let padding = [(group.padding.left, "padding.left"), (group.padding.right, "padding.right"),
        (group.padding.top, "padding.top"), (group.padding.bottom, "padding.bottom")].map(|(value, field)| bounded(value, field, 0, warn));
    let alignment = match group.child_alignment {
        LayoutAlignment::UpperLeft => [0.0, 0.0],
        LayoutAlignment::UpperCenter => [0.5, 0.0],
        LayoutAlignment::UpperRight => [1.0, 0.0],
        LayoutAlignment::MiddleLeft => [0.0, 0.5],
        LayoutAlignment::MiddleCenter => [0.5, 0.5],
        LayoutAlignment::MiddleRight => [1.0, 0.5],
        LayoutAlignment::LowerLeft => [0.0, 1.0],
        LayoutAlignment::LowerCenter => [0.5, 1.0],
        LayoutAlignment::LowerRight => [1.0, 1.0],
    };
    let kind = match group.kind {
        LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) => {
            let config = math::LinearLayout {
                spacing: bounded(linear.spacing, "spacing", 0, warn), reverse_arrangement: linear.reverse_arrangement,
                child_control_width: linear.child_control_width, child_control_height: linear.child_control_height,
                child_force_expand_width: linear.child_force_expand_width, child_force_expand_height: linear.child_force_expand_height,
            };
            if matches!(group.kind, LayoutGroupKind::Horizontal(_)) { LayoutKind::Horizontal(config) } else { LayoutKind::Vertical(config) }
        }
        LayoutGroupKind::Grid(grid) => {
            use me_scene::{GridConstraint, GridStartAxis, GridStartCorner};
            let start_corner = match grid.start_corner {
                GridStartCorner::UpperLeft => math::GridStartCorner::UpperLeft,
                GridStartCorner::UpperRight => math::GridStartCorner::UpperRight,
                GridStartCorner::LowerLeft => math::GridStartCorner::LowerLeft,
                GridStartCorner::LowerRight => math::GridStartCorner::LowerRight,
            };
            let start_axis = match grid.start_axis {
                GridStartAxis::Horizontal => math::GridStartAxis::Horizontal,
                GridStartAxis::Vertical => math::GridStartAxis::Vertical,
            };
            let mut count = |value: u32| {
                if value == 0 { warn("constraint.count", 1); }
                value.max(1)
            };
            let constraint = match grid.constraint {
                GridConstraint::Flexible => math::GridConstraint::Flexible,
                GridConstraint::FixedColumnCount(columns) => math::GridConstraint::FixedColumnCount(count(columns)),
                GridConstraint::FixedRowCount(rows) => math::GridConstraint::FixedRowCount(count(rows)),
            };
            let cell_size = [bounded(grid.cell_size[0], "cell_size.x", 1, warn), bounded(grid.cell_size[1], "cell_size.y", 1, warn)];
            let spacing = [bounded(grid.spacing[0], "spacing.x", 0, warn), bounded(grid.spacing[1], "spacing.y", 0, warn)];
            LayoutKind::Grid(math::GridLayout { cell_size, spacing, start_corner, start_axis, constraint })
        }
    };
    LayoutConfig { padding, alignment, kind }
}
