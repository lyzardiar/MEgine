//! Connect scene layout components to the pure solver in parent-local Canvas units.

use crate::canvas::{CanvasHierarchy, rect_is_finite, rect_spec};
use bevy_ecs::prelude::*;
use me_scene::{LayoutAlignment, LayoutGroupKind, RectTransform, UiCanvas, UiLayoutElement, UiLayoutGroup};
use me_ui::auto_layout::{self as math, LayoutConfig, LayoutItem, LayoutKind, LayoutMeasure};
use me_ui::rect_layout::CanvasRect;
use std::collections::HashMap;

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

#[derive(Default)]
pub(crate) struct CanvasAutoLayout {
    pub slots: HashMap<Entity, (CanvasRect, LayoutDriver)>,
    pub groups: HashMap<Entity, LayoutGroupInfo>,
    pub fallbacks: HashMap<Entity, LayoutElementFallback>,
    pub diagnostics: Vec<LayoutDiagnostic>,
}

pub(crate) struct MeasuredGroup {
    config: LayoutConfig,
    control_axes: [bool; 2],
    children: Vec<Entity>,
    items: Vec<LayoutItem>,
    skipped: usize,
    inactive: usize,
    ignored: usize,
}

impl CanvasAutoLayout {
    pub fn clear(&mut self) {
        self.slots.clear();
        self.groups.clear();
        self.fallbacks.clear();
        self.diagnostics.clear();
    }

    pub fn measure_root(&mut self, world: &World, hierarchy: &CanvasHierarchy, canvas: Entity, view_id: u64) -> HashMap<Entity, MeasuredGroup> {
        let mut preorder = Vec::new();
        let mut stack = vec![(canvas, None)];
        while let Some((entity, parent)) = stack.pop() {
            if entity != canvas && (!hierarchy.in_canvas(world, entity) || world.get::<RectTransform>(entity).is_some_and(|rect| !rect_is_finite(rect))) { continue; }
            preorder.push((entity, parent));
            stack.extend(hierarchy.children_of(entity).rev().map(|child| (child, Some(entity))));
        }

        let mut groups = HashMap::new();
        let mut items = HashMap::new();
        for (entity, parent) in preorder.into_iter().rev() {
            let Some(rect) = world.get::<RectTransform>(entity) else { continue; };
            let mut warn = |field, clamped_to| self.diagnostics.push(LayoutDiagnostic { view_id, canvas, entity, field, clamped_to });
            let authored_size = authored_preferred_size(rect);
            let element = world.get::<UiLayoutElement>(entity).copied().unwrap_or_default();
            let measured = enabled_group(world, entity).map(|group| {
                let config = layout_config(group, &mut warn);
                let children = hierarchy.children_of(entity);
                let total = children.len();
                let mut layout = MeasuredGroup {
                    config, control_axes: group.kind.control_axes(), children: Vec::new(), items: Vec::new(),
                    skipped: 0, inactive: 0, ignored: 0,
                };
                for child in children {
                    if let Some(item) = items.remove(&child) {
                        layout.children.push(child);
                        layout.items.push(item);
                    } else if !hierarchy.is_active(child) {
                        layout.inactive += 1;
                    } else if world.get::<UiCanvas>(child).is_none() && world.get::<UiLayoutElement>(child).is_some_and(|element| element.ignore_layout) {
                        layout.ignored += 1;
                    }
                }
                layout.skipped = total - layout.children.len();
                let measured = math::measure(config, &layout.items);
                groups.insert(entity, layout);
                measured
            });
            let fallback = measured.unwrap_or(LayoutMeasure { min: [0.0; 2], preferred: authored_size });
            let item = layout_item(element, fallback, authored_size, &mut warn);
            let parent_group = parent.and_then(|parent| enabled_group(world, parent));
            if entity != canvas && (measured.is_some() || parent_group.is_some()) {
                self.fallbacks.insert(entity, LayoutElementFallback {
                    min: fallback.min, preferred: fallback.preferred, flexible: parent_group.map_or([0.0; 2], group_flex), measured: measured.is_some(),
                });
                if parent_group.is_some() && !element.ignore_layout { items.insert(entity, item); }
            }
        }
        groups
    }

    pub fn arrange_group(&mut self, world: &World, entity: Entity, mut group: MeasuredGroup, local: CanvasRect, clipped: bool) {
        if group.control_axes.contains(&false) {
            for (&child, item) in group.children.iter().zip(&mut group.items) {
                let rect = world.get::<RectTransform>(child).unwrap();
                item.authored_size = rect_spec(rect).solve(local).size().to_array();
            }
        }
        let placed = math::arrange(group.config, local, &group.items);
        let slot_count = group.children.len();
        let overflow = (0..2).any(|axis| placed.content.min[axis] < placed.inner.min[axis] || placed.content.max[axis] > placed.inner.max[axis]);
        self.groups.insert(entity, LayoutGroupInfo {
            inner: placed.inner, content: placed.content, grid: placed.grid, participating: slot_count,
            skipped: group.skipped, inactive: group.inactive, ignored: group.ignored, overflow, clipped,
        });
        for (slot_index, (child, slot)) in group.children.into_iter().zip(placed.slots).enumerate() {
            self.slots.insert(child, (slot, LayoutDriver { parent: entity, control_axes: group.control_axes, slot_index, slot_count }));
        }
    }
}

fn enabled_group(world: &World, entity: Entity) -> Option<&UiLayoutGroup> {
    world.get::<UiLayoutGroup>(entity).filter(|group| group.enabled && world.get::<RectTransform>(entity).is_some())
}

pub(crate) fn authored_preferred_size(rect: &RectTransform) -> [f32; 2] {
    rect.size_delta.map(|size| if size.is_finite() { size.max(0.0) } else { 0.0 })
}

fn group_flex(group: &UiLayoutGroup) -> [f32; 2] {
    match group.kind {
        LayoutGroupKind::Horizontal(linear) | LayoutGroupKind::Vertical(linear) => [
            f32::from(u8::from(linear.child_control_width && linear.child_force_expand_width)),
            f32::from(u8::from(linear.child_control_height && linear.child_force_expand_height)),
        ],
        LayoutGroupKind::Grid(_) => [0.0; 2],
    }
}

fn layout_item(element: UiLayoutElement, fallback: LayoutMeasure, authored_size: [f32; 2], warn: &mut impl FnMut(&'static str, u8)) -> LayoutItem {
    let mut value = |value: Option<f32>, field| value.map(|value| bounded(value, field, 0, warn));
    let min = [value(element.min_width, "min_width").unwrap_or(fallback.min[0]), value(element.min_height, "min_height").unwrap_or(fallback.min[1])];
    let preferred = [value(element.preferred_width, "preferred_width").unwrap_or(fallback.preferred[0]), value(element.preferred_height, "preferred_height").unwrap_or(fallback.preferred[1])];
    let flexible = [value(element.flexible_width, "flexible_width"), value(element.flexible_height, "flexible_height")];
    LayoutItem { measure: LayoutMeasure { min, preferred }, authored_size, flexible }
}

fn bounded(value: f32, field: &'static str, replacement: u8, warn: &mut impl FnMut(&'static str, u8)) -> f32 {
    if value.is_finite() && (value > 0.0 || (replacement == 0 && value == 0.0)) { return value; }
    warn(field, replacement);
    f32::from(replacement)
}

fn layout_config(group: &UiLayoutGroup, warn: &mut impl FnMut(&'static str, u8)) -> LayoutConfig {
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
