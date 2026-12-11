//! Shared Scrollbar input, capture arbitration, and per-sample value changes.

use crate::canvas_scroll::{self, ScrollAxis, ScrollGesture, ScrollTarget};
use crate::canvas_scrollbar::{self, CanvasScrollbarIssue, CanvasScrollbarStatus};
use crate::{CanvasFrame, CanvasReceiver, CanvasRuntime, CanvasPointerSample, CanvasScrollStatus, CanvasWheelSample};
use bevy_ecs::prelude::*;
use me_base::Vec2;
use me_ecs::ParentEntity;
use me_platform::{MouseButton::Left, NavDirection};
use me_scene::{CanvasBindingSlot, ScrollRect, ScrollbarAxis, ScrollbarScrollTarget, UiScrollbar, resolve_scrollbar_scroll_rect, scene_record_id};
use me_ui::{UiRect, pointer::PointerAction, rect_layout::CanvasRect, scroll_math::scroll_wheel_delta};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasScrollbarChangeSource {
    TrackClick,
    TrackDrag,
    HandleDrag,
    TrackWheel,
    ViewportWheel,
    ViewportDrag,
    Keyboard,
    Gamepad,
    Accessibility,
    Script,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasScrollbarChange {
    /// The ScrollRect's stable ID for bound bars and the bar's ID in independent mode.
    pub stable_id: u64,
    pub axis: ScrollbarAxis,
    pub old_progress: f32,
    pub new_progress: f32,
    pub source: CanvasScrollbarChangeSource,
}

pub(crate) fn axis_index(axis: ScrollbarAxis) -> usize { usize::from(axis == ScrollbarAxis::Vertical) }

pub(crate) fn target_progress(status: CanvasScrollStatus, axis: ScrollbarAxis) -> f32 {
    match axis {
        ScrollbarAxis::Horizontal => status.normalized_position[0],
        ScrollbarAxis::Vertical => 1.0 - status.normalized_position[1],
    }
}

pub(crate) fn changed_progress(before: f32, after: f32) -> bool {
    before != after && (after == 0.0 || after == 1.0 || (after - before).abs() > 1e-6)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Projection {
    receiver: CanvasReceiver,
    view: u64,
    axis: ScrollbarAxis,
    track: CanvasRect,
    visible: UiRect,
    handle: Entity,
    target: Option<ScrollbarScrollTarget>,
    handle_length: f32,
    travel: f32,
    overflow: f32,
}

impl Projection {
    fn coordinate(self, frame: &CanvasFrame, position: [f32; 2]) -> Option<f32> {
        let point = frame.window_to_local(self.receiver.entity, position)?;
        let value = match self.axis {
            ScrollbarAxis::Horizontal => point.local[0] - self.track.min[0],
            ScrollbarAxis::Vertical => self.track.max[1] - point.local[1],
        };
        value.is_finite().then_some(value)
    }

    fn physical_axis(self, frame: &CanvasFrame) -> Option<Vec2> {
        let viewport = frame.view()?.viewport;
        let mut end = self.track.min;
        let axis = axis_index(self.axis);
        end[axis] = self.track.max[axis];
        let project = |point| viewport.target_to_window(frame.project_local(self.receiver.entity, point)?).map(Vec2::from_array);
        (project(end)? - project(self.track.min)?).try_normalize()
    }

    fn progress_at(self, frame: &CanvasFrame, position: [f32; 2], grab: f32) -> Option<f32> {
        Some(((self.coordinate(frame, position)? - grab) / self.travel).clamp(0.0, 1.0))
    }
}

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    Pending { projection: Projection, origin: [f32; 2], parallel: Vec2, ancestors: Vec<ScrollTarget> },
    Drag { projection: Projection, grab: f32, source: CanvasScrollbarChangeSource },
}

#[derive(Default)]
pub(crate) struct ScrollbarPointer(Gesture);

#[derive(Default)]
pub(crate) struct ScrollbarPointerResult {
    pub consumed: bool,
    pub value: Option<(Entity, f32, CanvasScrollbarChangeSource)>,
    pub handoff: Option<(ScrollGesture, [f32; 2])>,
}

impl ScrollbarPointer {
    fn projection(&self) -> Option<Projection> {
        match &self.0 { Gesture::Pending { projection, .. } | Gesture::Drag { projection, .. } => Some(*projection), Gesture::Idle => None }
    }

    pub fn pressed_receiver(&self) -> Option<CanvasReceiver> { Some(self.projection()?.receiver) }

    pub fn captured_receiver(&self) -> Option<CanvasReceiver> {
        match &self.0 { Gesture::Drag { projection, .. } => Some(projection.receiver), _ => None }
    }

    pub fn invalid_receiver(&self, frame: &CanvasFrame, world: &World) -> Option<CanvasReceiver> {
        let initial = self.projection()?;
        (pointer_projection(frame, world, initial.receiver.entity) != Some(initial)).then_some(initial.receiver)
    }

    pub fn press(&mut self, frame: &CanvasFrame, world: &World, owner: Entity, position: [f32; 2]) -> ScrollbarPointerResult {
        let Some(projection) = pointer_projection(frame, world, owner) else { return Default::default(); };
        let Some(position_on_track) = projection.coordinate(frame, position) else { return Default::default(); };
        let Some(on_handle) = canvas_scrollbar::scrollbar_hit(frame, owner, position) else { return Default::default(); };
        let mut result = ScrollbarPointerResult { consumed: true, ..Default::default() };
        if on_handle {
            let progress = frame.scrollbar_status(owner).expect("validated Scrollbar").progress;
            let grab = position_on_track - progress * projection.travel;
            self.0 = Gesture::Drag { projection, grab, source: CanvasScrollbarChangeSource::HandleDrag };
            return result;
        }
        let orthogonal = orthogonal_axis(projection.axis);
        let ancestors: Vec<_> = canvas_scroll::candidates(frame, world, owner, position).into_iter().filter(|&target| {
            target.receiver.entity != owner && canvas_scroll::pointer_geometry(frame, world, target).is_some_and(|geometry| geometry.supports(orthogonal))
        }).collect();
        if !ancestors.is_empty() && let Some(parallel) = projection.physical_axis(frame) {
            self.0 = Gesture::Pending { projection, origin: position, parallel, ancestors };
        } else {
            let grab = projection.handle_length * 0.5;
            result.value = projection.progress_at(frame, position, grab).map(|value| (owner, value, CanvasScrollbarChangeSource::TrackClick));
            self.0 = Gesture::Drag { projection, grab, source: CanvasScrollbarChangeSource::TrackDrag };
        }
        result
    }

    pub fn route(&mut self, frame: &CanvasFrame, world: &World, sample: CanvasPointerSample, threshold_scale: f32) -> ScrollbarPointerResult {
        let mut result = ScrollbarPointerResult { consumed: self.projection().is_some(), ..Default::default() };
        let release = sample.action == PointerAction::Release(Left);
        if let Some(position) = sample.position.filter(|point| point.iter().all(|coordinate| coordinate.is_finite())) {
            match &self.0 {
                Gesture::Pending { projection, origin, parallel, ancestors } if sample.action == PointerAction::Move || release => {
                    let delta = Vec2::from_array(position) - Vec2::from_array(*origin);
                    let distance = delta.length();
                    let axis = orthogonal_axis(projection.axis);
                    let nearest = ancestors.iter().filter_map(|&target| canvas_scroll::pointer_geometry(frame, world, target))
                        .find(|geometry| geometry.supports(axis));
                    let crossed = distance > 0.0 && distance >= nearest.map_or(6.0, |geometry| geometry.threshold()) * threshold_scale;
                    if crossed && parallel.perp_dot(delta).abs() > parallel.dot(delta).abs() && let Some(geometry) = nearest {
                        let gesture = if geometry.can_drag(axis) { ScrollGesture::Drag { target: geometry.target, axis } } else { ScrollGesture::Suppressed };
                        result.handoff = Some((gesture, *origin));
                        self.0 = Gesture::Idle;
                    } else if crossed || release {
                        let grab = projection.handle_length * 0.5;
                        result.value = projection.progress_at(frame, position, grab).map(|value| (projection.receiver.entity, value, CanvasScrollbarChangeSource::TrackClick));
                        self.0 = Gesture::Drag { projection: *projection, grab, source: CanvasScrollbarChangeSource::TrackDrag };
                    }
                }
                Gesture::Drag { projection, grab, source } if sample.action == PointerAction::Move => {
                    result.value = projection.progress_at(frame, position, *grab).map(|value| (projection.receiver.entity, value, *source));
                }
                _ => {}
            }
        }
        if release { self.0 = Gesture::Idle; }
        result
    }
}

pub(crate) fn actionable_status(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<CanvasScrollbarStatus> {
    let status = frame.scrollbar_status(owner).filter(|status| status.adjustable)?;
    world.get::<UiScrollbar>(owner).filter(|bar| bar.interactable && bar.axis == status.axis)?;
    (frame.active_in_world(world, owner, status.receiver.canvas)
        && frame.effective_group(owner).effective_alpha > 0.0
        && crate::canvas_focus::modal_panel(frame, world).is_none_or(|panel| crate::canvas_focus::within_panel(world, owner, panel))
        && CanvasBindingSlot::ScrollbarHandle.resolve(world, owner).ok() == status.handle
        && resolve_scrollbar_scroll_rect(world, owner) == Ok(status.target)).then_some(status)
}

fn pointer_projection(frame: &CanvasFrame, world: &World, owner: Entity) -> Option<Projection> {
    let status = actionable_status(frame, world, owner)?;
    if !frame.group_accepts_pointer(owner) { return None; }
    let length = status.track_rect.size()[axis_index(status.axis)];
    let handle_length = status.size * length;
    Some(Projection { receiver: status.receiver, view: frame.view()?.id, axis: status.axis,
        track: status.track_rect, visible: frame.clipped_screen_rect(owner)?, handle: status.handle?,
        target: status.target, handle_length, travel: length - handle_length, overflow: status.overflow })
}

fn orthogonal_axis(axis: ScrollbarAxis) -> ScrollAxis {
    match axis { ScrollbarAxis::Horizontal => ScrollAxis::Vertical, ScrollbarAxis::Vertical => ScrollAxis::Horizontal }
}

pub(crate) fn direction_step(axis: ScrollbarAxis, direction: NavDirection) -> Option<f32> {
    match (axis, direction) {
        (ScrollbarAxis::Horizontal, NavDirection::Right) | (ScrollbarAxis::Vertical, NavDirection::Down) => Some(0.1),
        (ScrollbarAxis::Horizontal, NavDirection::Left) | (ScrollbarAxis::Vertical, NavDirection::Up) => Some(-0.1),
        _ => None,
    }
}

pub(crate) fn hit_owner(frame: &CanvasFrame, world: &World, mut leaf: Entity, position: [f32; 2]) -> Option<Entity> {
    if frame.scrollbars.is_empty() { return None; }
    let canvas = frame.node(leaf)?.canvas;
    for _ in 0..world.entities().len() {
        if frame.owners.get(&leaf) != Some(&canvas) { return None; }
        if let Some(status) = frame.scrollbar_status(leaf).filter(|status| status.issue != Some(CanvasScrollbarIssue::ConflictingControl))
            && frame.window_to_local(leaf, position).is_some_and(|point| frame.scrollbar_contains(status, point))
        { return Some(leaf); }
        leaf = world.get::<ParentEntity>(leaf)?.0;
    }
    None
}

pub(crate) fn wheel_progress(frame: &CanvasFrame, world: &World, owner: Entity, sample: CanvasWheelSample) -> Option<(Entity, f32)> {
    pointer_projection(frame, world, owner)?;
    let status = frame.scrollbar_status(owner).filter(|status| status.overflow > 0.0)?;
    let target = status.target?.scroll_rect;
    let lines = canvas_scroll::wheel_lines(frame, sample)?;
    let component = match status.axis {
        ScrollbarAxis::Horizontal if lines.x == 0.0 => -lines.y,
        ScrollbarAxis::Horizontal => lines.x,
        ScrollbarAxis::Vertical => lines.y,
    };
    if component == 0.0 { return None; }
    let movement = scroll_wheel_delta(Vec2::splat(component), world.get::<ScrollRect>(target)?.scroll_sensitivity).x;
    let distance = if status.axis == ScrollbarAxis::Horizontal { -movement } else { movement };
    let progress = f64::from(status.progress) + f64::from(distance) / f64::from(status.overflow);
    Some((target, progress.clamp(0.0, 1.0) as f32))
}

#[derive(Clone, Copy)]
pub(crate) struct ViewportSample {
    status: CanvasScrollStatus,
    observed_axes: [bool; 2],
}

impl CanvasRuntime {
    pub fn take_scrollbar_changes(&mut self) -> Vec<CanvasScrollbarChange> { std::mem::take(&mut self.scrollbar_changes) }

    fn record_scrollbar_change(&mut self, world: &World, target: Entity, axis: ScrollbarAxis, old_progress: f32, new_progress: f32, source: CanvasScrollbarChangeSource) {
        if changed_progress(old_progress, new_progress) {
            self.scrollbar_changes.push(CanvasScrollbarChange { stable_id: scene_record_id(world, target).unwrap_or_else(|| target.to_bits()), axis, old_progress, new_progress, source });
        }
    }

    pub(crate) fn viewport_scrollbar_sample(&self, world: &World, target: Entity) -> Option<ViewportSample> {
        if !self.standard.playing { return None; }
        let mut observed_axes = [false; 2];
        for status in self.frame.scrollbars.values() {
            if status.issue.is_none() && status.target.is_some_and(|binding| binding.scroll_rect == target)
            {
                observed_axes[axis_index(status.axis)] = true;
            }
        }
        observed_axes.into_iter().any(|observed| observed).then(|| self.scroll_status(world, target)).flatten()
            .map(|status| ViewportSample { status, observed_axes })
    }

    pub(crate) fn finish_viewport_scrollbar_sample(&mut self, world: &World, before: Option<ViewportSample>, source: CanvasScrollbarChangeSource) {
        let Some(before) = before else { return; };
        let target = before.status.receiver.entity;
        let Some(after) = self.scroll_status(world, target).filter(|status| status.viewport == before.status.viewport && status.content == before.status.content)
        else { return; };
        for axis in [ScrollbarAxis::Horizontal, ScrollbarAxis::Vertical] {
            if before.observed_axes[axis_index(axis)] {
                self.record_scrollbar_change(world, target, axis, target_progress(before.status, axis), target_progress(after, axis), source);
            }
        }
    }

    /// Apply one user sample and refresh layout before reading back the final value.
    pub fn set_scrollbar_progress(&mut self, world: &mut World, owner: Entity, progress: f32, source: CanvasScrollbarChangeSource) -> bool {
        if self.nav.paused || !self.standard.playing || !progress.is_finite() { return false; }
        let Some(view) = self.frame.view() else { return false; };
        let Some(status) = actionable_status(&self.frame, world, owner) else { return false; };
        let progress = progress.clamp(0.0, 1.0);
        if !changed_progress(status.progress, progress) { return false; }
        let (entity, axis, old) = (status.target.map_or(owner, |target| target.scroll_rect), status.axis, status.progress);
        let changed = canvas_scrollbar::set_progress(&mut self.frame, world, status.receiver, progress);
        if changed {
            self.relayout(world, view);
            let new_progress = if status.target.is_some() {
                self.store_scroll_position(world, entity).map(|current| target_progress(current, axis))
            } else {
                self.frame.scrollbar_status(owner).map(|current| current.progress)
            };
            if let Some(new) = new_progress { self.record_scrollbar_change(world, entity, axis, old, new, source); }
        }
        changed
    }
}
