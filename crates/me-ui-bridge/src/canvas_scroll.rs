//! Scroll geometry, viewport picking and physical-pointer arbitration.

use crate::canvas_fit_scroll::{FittedScroll, FittedScrolls, LegacyScroll, authored_position, transformed_rect};
use crate::{CanvasControlIssue, CanvasFrame, CanvasReceiver, CanvasView};
use bevy_ecs::prelude::*;
use me_base::{Mat3, Vec2};
use me_ecs::ParentEntity;
use me_scene::{CanvasBindingError, CanvasBindingSlot, RectMask2D, RectTransform, ScrollMovementType, ScrollRect, ScrollbarAxis, UiImage};
use me_ui::rect_layout::CanvasRect;
use me_ui::scroll_math::{ScrollBounds, ScrollMovement, padded_mask_rect, scroll_drag_delta, scroll_wheel_delta};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasWheelDelta {
    Lines([f32; 2]),
    PhysicalPixels([f32; 2]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasWheelSample {
    pub pointer_id: u64,
    /// Physical window position, including the host's content-slot offset.
    pub position: [f32; 2],
    pub delta: CanvasWheelDelta,
    pub shift: bool,
    /// Host clock or deterministic replay time in milliseconds.
    pub time: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CanvasWheelResult {
    pub consumed: bool,
    pub scroll: Option<CanvasScrollStatus>,
    pub layout_changed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasScrollStatus {
    pub receiver: CanvasReceiver,
    pub viewport: Entity,
    pub content: Entity,
    pub normalized_position: [f32; 2],
    pub overflow: [f32; 2],
    /// Canvas logical units from the viewport's left and top edges.
    pub offset: [f32; 2],
    pub viewport_size: [f32; 2],
    pub content_size: [f32; 2],
    /// The offset is session state, independent of the authored RectTransform.
    pub fitted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScrollTarget {
    pub receiver: CanvasReceiver,
    viewport: Entity,
    content: Entity,
}

#[derive(Clone, Copy)]
pub(crate) struct ScrollLayout {
    target: ScrollTarget,
    overflow: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollAxis { Horizontal, Vertical }

impl From<ScrollbarAxis> for ScrollAxis {
    fn from(axis: ScrollbarAxis) -> Self {
        match axis { ScrollbarAxis::Horizontal => Self::Horizontal, ScrollbarAxis::Vertical => Self::Vertical }
    }
}

impl ScrollAxis {
    fn dominant(vector: Vec2) -> Self { if vector.x.abs() > vector.y.abs() { Self::Horizontal } else { Self::Vertical } }

    fn other(self) -> Self { if self == Self::Horizontal { Self::Vertical } else { Self::Horizontal } }
    pub(crate) fn index(self) -> usize { if self == Self::Horizontal { 0 } else { 1 } }

    fn enabled(self, scroll: ScrollRect) -> bool {
        if self == Self::Horizontal { scroll.horizontal } else { scroll.vertical }
    }
}

#[derive(Default)]
pub(crate) enum ScrollGesture {
    #[default]
    Idle,
    Pending { origin: Vec2, targets: Vec<ScrollTarget> },
    Drag { target: ScrollTarget, axis: ScrollAxis },
    // A cancelled press cannot be revived before the matching Up or Cancel.
    Suppressed,
}

impl ScrollGesture {
    pub fn receiver(&self) -> Option<CanvasReceiver> {
        match self {
            Self::Drag { target, .. } => Some(target.receiver),
            _ => None,
        }
    }

    pub fn consumes_pointer(&self) -> bool { matches!(self, Self::Drag { .. } | Self::Suppressed) }
}

#[derive(Clone, Copy)]
pub(crate) struct ScrollGeometry {
    pub target: ScrollTarget,
    scroll: ScrollRect,
    bounds: ScrollBounds,
    parent_from_viewport: Mat3,
    fitted: Option<FittedScroll>,
    viewport_size: [f32; 2],
    content_size: [f32; 2],
    content_rect: CanvasRect,
    offset: [f32; 2],
}

impl ScrollGeometry {
    pub(crate) fn script_binding(self) -> me_script::ScriptScrollRectBinding {
        me_script::ScriptScrollRectBinding { owner: self.target.receiver.entity, canvas: self.target.receiver.canvas,
            viewport: self.target.viewport, content: self.target.content }
    }

    pub(crate) fn script_position(self) -> [f64; 2] { self.bounds.normalized_position_f64() }

    pub(crate) fn set_script_position(self, world: &mut World, fitted: &mut FittedScrolls, value: [f64; 2], resized: [bool; 2]) -> Option<CanvasScrollStatus> {
        let (delta, position, axes) = self.bounds.checked_normalized_delta(value)?;
        let applied = Vec2::from_array(delta.map(|axis| axis as f32));
        let parent_delta = self.parent_from_viewport.transform_vector2(applied);
        if !parent_delta.is_finite() || !(Vec2::from_array(self.content_rect.min) + applied).is_finite()
            || !(Vec2::from_array(self.content_rect.max) + applied).is_finite() { return None; }
        if self.fitted.is_none() && !(Vec2::from_array(world.get::<RectTransform>(self.target.content)?.anchored_position) + parent_delta).is_finite() {
            return None;
        }
        let reconcile = (0..2).any(|i| axes[i] && resized[i]);
        if !self.move_content(world, fitted, applied) && !reconcile { return None; }
        let mut status = self.status();
        for i in 0..2 {
            if axes[i] {
                status.normalized_position[i] = position[i] as f32;
                status.offset[i] += if i == 0 { -applied.x } else { applied.y };
            }
        }
        if self.fitted.is_none() && matches!(self.scroll.movement_type, ScrollMovementType::Clamped | ScrollMovementType::Elastic) {
            self.store_legacy_axes(world, status.normalized_position, axes);
        }
        Some(status)
    }

    pub fn status(self) -> CanvasScrollStatus {
        CanvasScrollStatus {
            receiver: self.target.receiver, viewport: self.target.viewport, content: self.target.content,
            normalized_position: self.fitted.map_or_else(|| self.bounds.normalized_position().to_array(), FittedScroll::normalized),
            overflow: self.fitted.map_or_else(|| self.bounds.overflow().to_array(), |fit| fit.overflow),
            offset: self.fitted.map_or(self.offset, |fit| fit.offset), viewport_size: self.viewport_size, content_size: self.content_size,
            fitted: self.fitted.is_some(),
        }
    }

    pub fn supports(self, axis: ScrollAxis) -> bool { axis.enabled(self.scroll) }

    pub(crate) fn can_drag(self, axis: ScrollAxis) -> bool {
        self.supports(axis) && (self.scroll.movement_type != ScrollMovementType::Clamped || self.bounds.overflow()[axis.index()] > 0.0)
    }

    pub(crate) fn threshold(self) -> f32 {
        let threshold = self.scroll.drag_threshold_px;
        if threshold.is_finite() { threshold.max(0.0) } else { 6.0 }
    }

    fn move_content(self, world: &mut World, fitted: &mut FittedScrolls, applied: Vec2) -> bool {
        if self.fitted.is_some() { return fitted.move_by(self.target.receiver.entity, applied); }
        self.move_legacy_content(world, applied)
    }

    fn move_legacy_content(self, world: &mut World, applied: Vec2) -> bool {
        let Some(mut rect) = world.get_mut::<RectTransform>(self.target.content) else { return false };
        let delta = self.parent_from_viewport.transform_vector2(applied);
        let before = Vec2::from_array(rect.anchored_position);
        let after = before + delta;
        if !after.is_finite() || after == before { return false; }
        rect.anchored_position = after.to_array();
        true
    }

    pub(crate) fn move_content_unchecked(self, world: &mut World, fitted: &mut FittedScrolls, applied: Vec2) -> bool {
        self.move_content(world, fitted, applied)
    }

    pub(crate) fn set_axis_progress(self, world: &mut World, fitted: &mut FittedScrolls, axis: ScrollAxis, progress: f32) -> bool {
        let i = axis.index();
        if self.scroll.movement_type == ScrollMovementType::Unrestricted || !self.supports(axis) || self.status().overflow[i] <= 0.0 { return false; }
        if let Some(state) = self.fitted { return fitted.set_axis_offset(self.target.receiver.entity, i, progress * state.overflow[i]); }
        let mut position = self.scroll.normalized_position;
        position[i] = if i == 0 { progress } else { 1.0 - progress };
        let axes = [i == 0, i == 1];
        let changed = self.move_legacy_axes(world, position, axes);
        if changed { self.store_legacy_axes(world, position, axes); }
        changed
    }

    pub(crate) fn sync_legacy_axes(self, world: &mut World, normalized: [f32; 2], axes: [bool; 2]) -> bool {
        if !axes.into_iter().any(|axis| axis) { return false; }
        let changed = self.move_legacy_axes(world, normalized, axes);
        self.store_legacy_axes(world, normalized, axes);
        changed
    }

    fn move_legacy_axes(self, world: &mut World, normalized: [f32; 2], axes: [bool; 2]) -> bool {
        let requested = self.bounds.delta_to_normalized(normalized.into());
        let applied = Vec2::from_array(std::array::from_fn(|i| if axes[i] { requested[i] } else { 0.0 }));
        self.move_legacy_content(world, applied)
    }

    fn store_legacy_axes(self, world: &mut World, normalized: [f32; 2], axes: [bool; 2]) {
        if let Some(mut scroll) = world.get_mut::<ScrollRect>(self.target.receiver.entity) {
            for (i, next) in normalized.into_iter().enumerate() {
                if axes[i] && scroll.normalized_position[i] != next { scroll.normalized_position[i] = next; }
            }
        }
    }

    pub fn wheel(self, world: &mut World, fitted: &mut FittedScrolls, lines: Vec2) -> bool {
        self.move_content(world, fitted, self.bounds.clamp_delta(scroll_wheel_delta(lines, self.scroll.scroll_sensitivity)))
    }

    pub(crate) fn drag_applied(self, world: &mut World, frame: &mut CanvasFrame, axis: ScrollAxis, from: [f32; 2], to: [f32; 2], touch: bool) -> (bool, bool, Vec2) {
        if !self.can_drag(axis) { return (false, true, Vec2::ZERO); }
        let project = |position| {
            if touch { frame.window_to_touch_local(self.target.viewport, position) } else { frame.window_to_local(self.target.viewport, position) }
        };
        let Some((previous, current)) = project(from).zip(project(to)) else { return (false, !touch, Vec2::ZERO); };
        if !previous.in_frustum || !current.in_frustum { return (false, !touch, Vec2::ZERO); }
        let mut requested = scroll_drag_delta(previous.local.into(), current.local.into());
        if touch { requested[1 - axis.index()] = 0.0; }
        let applied = if self.scroll.movement_type == ScrollMovementType::Elastic {
            let status = self.status();
            Vec2::from_array(std::array::from_fn(|i| {
                if !self.supports(if i == 0 { ScrollAxis::Horizontal } else { ScrollAxis::Vertical }) {
                    0.0
                } else {
                    crate::canvas_scroll_inertia::elastic_axis_delta(i, status.offset[i], status.overflow[i], status.viewport_size[i], requested[i])
                }
            }))
        } else {
            self.bounds.clamp_delta(requested)
        };
        let changed = self.move_content(world, &mut frame.fitted_scrolls, applied);
        let axis = axis.index();
        let clamped = self.scroll.movement_type == ScrollMovementType::Clamped;
        let limit = self.bounds.clamp_delta(Vec2::splat(requested[axis].signum() * f32::MAX));
        let at_edge = clamped && requested[axis] != 0.0 && (applied[axis] - limit[axis]).abs() <= 0.0001;
        (changed, at_edge && !touch, if changed { applied } else { Vec2::ZERO })
    }
}

pub(crate) fn scroll_binding(world: &World, owner: Entity) -> Result<(Entity, Entity), CanvasControlIssue> {
    let viewport = CanvasBindingSlot::ScrollViewport.resolve(world, owner).map_err(CanvasControlIssue::InvalidScrollViewport)?;
    let content = CanvasBindingSlot::ScrollContent.resolve(world, owner).map_err(|error| match error {
        CanvasBindingError::Unassigned => CanvasControlIssue::ScrollContentUnassigned,
        _ => CanvasControlIssue::InvalidScrollContent(error),
    })?;
    Ok((viewport, content))
}

pub(crate) fn scroll_geometry(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<ScrollGeometry> {
    compute_scroll_geometry(frame, world, owner, ScrollUse::Pointer)
}

pub(crate) fn scrollbar_target_geometry(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<ScrollGeometry> {
    compute_scroll_geometry(frame, world, owner, ScrollUse::Scrollbar)
}

pub(crate) fn script_scroll_geometry(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<ScrollGeometry> {
    compute_scroll_geometry(frame, world, owner, ScrollUse::Script)
}

pub(crate) fn legacy_scroll_snapshot(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<LegacyScroll> {
    let geometry = scroll_geometry(frame, world, owner)?;
    if geometry.fitted.is_some() { return None; }
    Some(LegacyScroll { viewport: geometry.target.viewport, content: geometry.target.content,
        authored: authored_position(geometry.scroll), offset: geometry.offset })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrollUse { Pointer, Scrollbar, Script }

fn compute_scroll_geometry(frame: &CanvasFrame, world: &World, owner: Entity, usage: ScrollUse) -> Option<ScrollGeometry> {
    let scroll = *world.get::<ScrollRect>(owner)?;
    if !scroll.enabled || (usage != ScrollUse::Script && !scroll.horizontal && !scroll.vertical) { return None; }
    let owner_node = frame.node(owner)?;
    let (viewport, content) = scroll_binding(world, owner).ok()?;
    let viewport_node = frame.node(viewport)?;
    let content_node = frame.node(content)?;
    if usage != ScrollUse::Script && viewport_node.children_clipped_out || !viewport_node.local_rect.size().cmpgt(Vec2::ZERO).all()
        || usage == ScrollUse::Scrollbar && viewport_node.local_from_plane.is_none() { return None; }
    let fitted = frame.fitted_scrolls.get(owner, viewport, content);
    if fitted.is_none() && (frame.fitted_scrolls.manages(content) || usage == ScrollUse::Pointer && !content_node.local_rect.size().cmpgt(Vec2::ZERO).all()) { return None; }
    if ![owner, viewport, content].into_iter().all(|entity| frame.active_in_world(world, entity, owner_node.canvas)) { return None; }
    let viewport_from_content = viewport_node.plane_from_local.try_inverse()? * content_node.plane_from_local;
    let parent_from_viewport = content_node.plane_from_parent.try_inverse()? * viewport_node.plane_from_local;
    let content_rect = transformed_rect(content_node.local_rect, viewport_from_content)?;
    if !parent_from_viewport.is_finite() { return None; }
    let viewport_rect = viewport_node.local_rect;
    let offset = [viewport_rect.min[0] - content_rect.min[0], content_rect.max[1] - viewport_rect.max[1]];
    if usage == ScrollUse::Script && (!viewport_rect.size().is_finite() || !content_rect.size().is_finite()
        || !offset.into_iter().all(f32::is_finite)) { return None; }
    let movement = match scroll.movement_type {
        ScrollMovementType::Clamped => ScrollMovement::Clamped,
        ScrollMovementType::Elastic => ScrollMovement::Elastic,
        ScrollMovementType::Unrestricted => ScrollMovement::Unrestricted,
    };
    let bounds = ScrollBounds::new(viewport_rect, content_rect, [scroll.horizontal, scroll.vertical], movement);
    let receiver = CanvasReceiver { entity: owner, canvas: owner_node.canvas };
    Some(ScrollGeometry { target: ScrollTarget { receiver, viewport, content }, scroll, bounds, parent_from_viewport, fitted,
        viewport_size: viewport_rect.size().to_array(), content_size: content_rect.size().to_array(), content_rect, offset })
}

pub(crate) fn geometry_for(frame: &CanvasFrame, world: &World, target: ScrollTarget) -> Option<ScrollGeometry> {
    scroll_geometry(frame, world, target.receiver.entity).filter(|geometry| geometry.target == target)
}

pub(crate) fn pointer_geometry(frame: &CanvasFrame, world: &World, target: ScrollTarget) -> Option<ScrollGeometry> {
    if !frame.group_accepts_pointer(target.receiver.entity) || frame.clipped_screen_rect(target.viewport).is_none() { return None; }
    geometry_for(frame, world, target)
}

fn visible_viewport(frame: &CanvasFrame, target: ScrollTarget, position: [f32; 2]) -> bool {
    let Some(point) = frame.window_to_local(target.viewport, position) else { return false };
    let Some(node) = frame.node(target.viewport) else { return false };
    !node.children_clipped_out && point.in_view && point.in_frustum && point.in_rect && point.in_clip && frame.clips().contains_at(node.children_clip_chain, point.plane.into(), point.target)
}

pub(crate) fn candidates(frame: &CanvasFrame, world: &World, leaf: Entity, position: [f32; 2]) -> Vec<ScrollTarget> {
    let Some(canvas) = frame.node(leaf).map(|node| node.canvas) else { return Vec::new(); };
    let mut candidate = leaf;
    let mut result = Vec::new();
    while frame.owners.get(&candidate) == Some(&canvas) {
        if frame.group_accepts_pointer(candidate) && let Some(geometry) = scroll_geometry(frame, world, candidate) && visible_viewport(frame, geometry.target, position) {
            result.push(geometry.target);
        }
        if candidate == canvas { break; }
        let Some(parent) = world.get::<ParentEntity>(candidate) else { break; };
        candidate = parent.0;
    }
    result
}

pub(crate) fn upgrade_drag(frame: &CanvasFrame, world: &World, origin: Vec2, position: Vec2, targets: &[ScrollTarget], threshold_scale: f32) -> Option<ScrollGesture> {
    let displacement = position - origin;
    if !displacement.is_finite() || displacement == Vec2::ZERO { return None; }
    let distance = displacement.length();
    let axis = ScrollAxis::dominant(displacement);
    let mut crossed_threshold = false;
    for &target in targets {
        let Some(geometry) = pointer_geometry(frame, world, target) else { continue; };
        if distance < geometry.threshold() * threshold_scale { continue; }
        crossed_threshold = true;
        if geometry.supports(axis) {
            return Some(if geometry.can_drag(axis) { ScrollGesture::Drag { target, axis } } else { ScrollGesture::Suppressed });
        }
    }
    // Honour a matching ancestor's custom threshold before discarding the pending click.
    if targets.iter().any(|&target| pointer_geometry(frame, world, target).is_some_and(|geometry| geometry.supports(axis))) {
        return None;
    }
    crossed_threshold.then_some(ScrollGesture::Suppressed)
}

pub(crate) fn wheel_lines(frame: &CanvasFrame, sample: CanvasWheelSample) -> Option<Vec2> {
    let dpi = frame.view()?.viewport.dpi_scale;
    let lines = match sample.delta {
        CanvasWheelDelta::Lines(lines) => Vec2::from_array(lines),
        CanvasWheelDelta::PhysicalPixels(pixels) if dpi > 0.0 => Vec2::from_array(pixels) / (24.0 * dpi),
        CanvasWheelDelta::PhysicalPixels(_) => return None,
    };
    (lines.is_finite() && lines != Vec2::ZERO).then_some(lines)
}

pub(crate) fn wheel_target(frame: &CanvasFrame, world: &World, leaf: Entity, sample: CanvasWheelSample) -> Option<(ScrollGeometry, Vec2)> {
    let lines = wheel_lines(frame, sample)?;
    let targets = candidates(frame, world, leaf, sample.position);
    let dominant = ScrollAxis::dominant(lines);
    for axis in [dominant, dominant.other()] {
        let mut movement = Vec2::ZERO;
        movement[axis.index()] = if axis == ScrollAxis::Horizontal && lines.x == 0.0 && sample.shift { lines.y } else { lines[axis.index()] };
        if movement == Vec2::ZERO { continue; }
        if let Some(geometry) = targets.iter().find_map(|&target| pointer_geometry(frame, world, target).filter(|geometry| geometry.supports(axis))) {
            return Some((geometry, movement));
        }
    }
    None
}

pub(crate) fn reconcile_scrolls(frame: &CanvasFrame, world: &mut World, initialized: &mut HashMap<Entity, ScrollLayout>) -> bool {
    initialized.retain(|_, previous| geometry_for(frame, world, previous.target).is_some_and(|geometry| geometry.fitted.is_none()));
    let mut layout_changed = false;
    for node in &frame.nodes {
        let Some(geometry) = scroll_geometry(frame, world, node.entity).filter(|geometry| geometry.fitted.is_none()) else { continue; };
        let layout = ScrollLayout { target: geometry.target, overflow: geometry.bounds.overflow() };
        let previous = initialized.insert(node.entity, layout);
        let changed_frame = previous.is_none_or(|old| old.target != layout.target || (old.overflow - layout.overflow).abs().max_element() > 0.001);
        if geometry.scroll.movement_type == ScrollMovementType::Unrestricted { continue; }
        let delta = if geometry.scroll.movement_type == ScrollMovementType::Elastic {
            if previous.is_none() {
                geometry.bounds.delta_to_normalized(geometry.scroll.normalized_position.into())
            } else {
                continue;
            }
        } else if changed_frame {
            geometry.bounds.delta_to_normalized(geometry.scroll.normalized_position.into())
        } else {
            geometry.bounds.clamp_delta(Vec2::ZERO)
        };
        layout_changed |= geometry.move_legacy_content(world, delta);
    }
    layout_changed
}

pub(crate) fn store_position(world: &mut World, fitted: &mut FittedScrolls, status: CanvasScrollStatus) {
    if status.fitted { return; }
    if let Some(mut scroll) = world.get_mut::<ScrollRect>(status.receiver.entity) {
        let [x, y] = status.normalized_position;
        let previous = scroll.normalized_position;
        let next = [if scroll.horizontal { x } else { previous[0] }, if scroll.vertical { y } else { previous[1] }];
        if previous != next { scroll.normalized_position = next; }
        fitted.store_legacy_position(status.receiver.entity, authored_position(*scroll));
    }
}

/// Reveal an already visible focus target, from the innermost scroll content outward.
pub(crate) fn reveal(frame: &mut CanvasFrame, world: &mut World, entity: Entity, view: CanvasView, inputs: &crate::canvas_input_field::CanvasInputFields) -> bool {
    let Some(node) = frame.node(entity) else { return false; };
    let canvas = node.canvas;
    let mut inside = entity;
    let mut path = HashSet::new();
    let mut changed = false;
    while let Some(parent) = world.get::<ParentEntity>(inside).map(|parent| parent.0) {
        if frame.owners.get(&parent) != Some(&canvas) || !path.insert(inside) { break; }
        if frame.group_interactable(parent) && let Some(geometry) = scroll_geometry(frame, world, parent)
            && path.contains(&geometry.target.content)
            && let Some(delta) = reveal_delta(frame, world, entity, geometry.target.viewport)
        {
            let content = geometry.target.content;
            let previous = world.get::<RectTransform>(content).unwrap().anchored_position;
            if geometry.move_content(world, &mut frame.fitted_scrolls, geometry.bounds.clamp_delta(delta)) {
                frame.rebuild(world, view, Some(inputs));
                if frame.clipped_screen_rect(entity).is_some() {
                    if let Some(updated) = geometry_for(frame, world, geometry.target) {
                        store_position(world, &mut frame.fitted_scrolls, updated.status());
                    }
                    changed = true;
                } else {
                    if let Some(fitted) = geometry.fitted {
                        frame.fitted_scrolls.restore(geometry.target.receiver.entity, fitted);
                    } else {
                        world.get_mut::<RectTransform>(content).unwrap().anchored_position = previous;
                    }
                    frame.rebuild(world, view, Some(inputs));
                }
            }
        }
        inside = parent;
    }
    changed
}

fn reveal_delta(frame: &CanvasFrame, world: &World, entity: Entity, viewport: Entity) -> Option<Vec2> {
    let node = frame.node(entity)?;
    let window = frame.node(viewport)?;
    let window_from_node = window.local_from_plane? * node.paint_to_plane;
    let [left, bottom] = node.local_rect.min;
    let [right, top] = node.local_rect.max;
    let corners = [[left, bottom], [left, top], [right, bottom], [right, top]].map(|p| window_from_node.transform_point2(p.into()));
    if !corners.iter().all(|corner| corner.is_finite()) { return None; }
    let min = corners.into_iter().reduce(Vec2::min)?;
    let max = corners.into_iter().reduce(Vec2::max)?;
    let rect = if let Some(mask) = world.get::<RectMask2D>(viewport).filter(|mask| mask.enabled) {
        let image_clip = world.get::<UiImage>(viewport).is_some_and(|image| image.clip_children);
        padded_mask_rect(window.local_rect, mask.padding, image_clip)?
    } else { window.local_rect };
    Some(Vec2::from_array(std::array::from_fn(|axis| {
        let to_min = rect.min[axis] - min[axis];
        let to_max = rect.max[axis] - max[axis];
        // If the item covers both edges, it already shows as much as the window can display.
        if to_min > 0.0 && to_max < 0.0 { 0.0 }
        else if to_min > 0.0 { to_min }
        else { to_max.min(0.0) }
    })))
}
