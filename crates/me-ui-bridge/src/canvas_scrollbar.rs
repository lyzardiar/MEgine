//! Frame geometry and axis updates shared by Scrollbar input and presentation.

use crate::canvas_scroll::{ScrollAxis, scrollbar_target_geometry};
use crate::{CanvasFrame, CanvasReceiver, CanvasScrollStatus};
use bevy_ecs::prelude::*;
use me_scene::{CanvasBindingError, CanvasBindingSlot, ScrollbarAxis, ScrollbarScrollTarget, UiButton, UiDropdown, UiInputField, UiScrollbar, UiSlider, UiToggle, resolve_scrollbar_scroll_rect};
use me_ui::rect_layout::CanvasRect;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasScrollbarIssue {
    ConflictingControl,
    HandleBinding(CanvasBindingError),
    TargetBinding(CanvasBindingError),
    InvalidTrackGeometry,
    InvalidHandleGeometry,
    InvalidTargetGeometry,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasScrollbarStatus {
    pub receiver: CanvasReceiver,
    pub axis: ScrollbarAxis,
    pub handle: Option<Entity>,
    pub target: Option<ScrollbarScrollTarget>,
    /// Both rectangles are in the receiver's Y-up local space.
    pub track_rect: CanvasRect,
    pub handle_rect: Option<CanvasRect>,
    pub progress: f32,
    pub size: f32,
    pub overflow: f32,
    pub adjustable: bool,
    pub issue: Option<CanvasScrollbarIssue>,
}

#[derive(Clone, Copy)]
struct ScrollbarBinding {
    axis: ScrollbarAxis,
    handle: Result<Entity, CanvasBindingError>,
    target: Result<Option<ScrollbarScrollTarget>, CanvasBindingError>,
    conflicting_control: bool,
}

#[derive(Default)]
pub(crate) struct ScrollbarBindings {
    bars: HashMap<Entity, ScrollbarBinding>,
    pub handles: HashMap<Entity, Entity>,
    pub axes: HashMap<Entity, [bool; 2]>,
}

impl ScrollbarBindings {
    pub fn is_receiver(&self, entity: Entity) -> bool { self.bars.get(&entity).is_some_and(|binding| !binding.conflicting_control) }

    pub fn collect(world: &World) -> Self {
        let mut bindings = Self::default();
        let Some(mut query) = world.try_query::<(Entity, &UiScrollbar)>() else { return bindings; };
        for (entity, bar) in query.iter(world) {
            let handle = CanvasBindingSlot::ScrollbarHandle.resolve(world, entity);
            let target = resolve_scrollbar_scroll_rect(world, entity);
            let conflicting_control = world.get::<UiButton>(entity).is_some() || world.get::<UiInputField>(entity).is_some()
                || world.get::<UiSlider>(entity).is_some() || world.get::<UiToggle>(entity).is_some() || world.get::<UiDropdown>(entity).is_some();
            bindings.bars.insert(entity, ScrollbarBinding { axis: bar.axis, handle, target, conflicting_control });
            if conflicting_control { continue; }
            if let Ok(handle) = handle {
                let owner = bindings.handles.entry(handle).or_insert(entity);
                if entity < *owner { *owner = entity; }
            }
        }
        for (&entity, binding) in &bindings.bars {
            if let Ok(handle) = binding.handle && bindings.handles.get(&handle) == Some(&entity) && !bindings.handles.contains_key(&entity)
                && let Ok(Some(target)) = binding.target {
                let axis = ScrollAxis::from(binding.axis).index();
                bindings.axes.entry(target.scroll_rect).or_default()[axis] = true;
            }
        }
        bindings
    }
}

#[derive(Clone, Copy)]
pub(crate) struct ScrollbarLegacyLayout {
    pub status: CanvasScrollStatus,
    pub axes: [bool; 2],
}

impl CanvasFrame {
    pub fn scrollbar_status(&self, entity: Entity) -> Option<CanvasScrollbarStatus> { self.scrollbars.get(&entity).copied() }

    /// The receiver that presents this Handle image using its frame-derived rectangle.
    pub fn scrollbar_handle_owner(&self, entity: Entity) -> Option<Entity> { self.scrollbar_handles.get(&entity).copied() }

    pub(crate) fn rebuild_scrollbars(&mut self, world: &World, bindings: ScrollbarBindings) {
        self.scrollbar_handles = bindings.handles;
        self.scrollbars = bindings.bars.into_iter().filter_map(|(entity, binding)| {
            let status = scrollbar_status(self, world, entity, binding)?;
            Some((entity, status))
        }).collect();
    }
}

fn scrollbar_status(frame: &CanvasFrame, world: &World, entity: Entity, binding: ScrollbarBinding) -> Option<CanvasScrollbarStatus> {
    let node = frame.node(entity)?;
    let bar = world.get::<UiScrollbar>(entity)?;
    let index = ScrollAxis::from(bar.axis).index();
    let (mut progress, mut size) = bar.effective_values();
    let mut overflow = 0.0;
    let handle = binding.handle.ok();
    let target = binding.target.ok().flatten();
    let track_rect = node.local_rect;
    let track_size = track_rect.size();
    let mut issue = if binding.conflicting_control || frame.scrollbar_handle_owner(entity).is_some() { Some(CanvasScrollbarIssue::ConflictingControl) }
        else if let Err(error) = binding.handle { Some(CanvasScrollbarIssue::HandleBinding(error)) }
        else { binding.target.err().map(CanvasScrollbarIssue::TargetBinding) };
    if issue.is_none() && handle.is_some_and(|handle| frame.scrollbar_handle_owner(handle) != Some(entity) || frame.node(handle).is_none()) {
        issue = Some(CanvasScrollbarIssue::InvalidHandleGeometry);
    }
    if issue.is_none() && (!track_size.is_finite() || track_size.min_element() <= 0.0 || node.local_from_plane.is_none()) {
        issue = Some(CanvasScrollbarIssue::InvalidTrackGeometry);
    }
    if let Some(target) = target {
        if let Some(status) = scrollbar_target_geometry(frame, world, target.scroll_rect).map(|geometry| geometry.status())
            .filter(|status| status.viewport == target.viewport && status.content == target.content
                && [status.viewport_size[index], status.content_size[index], status.overflow[index], status.normalized_position[index]].into_iter().all(f32::is_finite))
        {
            let viewport = status.viewport_size[index];
            let content = status.content_size[index];
            overflow = status.overflow[index];
            progress = axis_progress(index, status.normalized_position[index]);
            size = if overflow > 0.0 && content > 0.0 { (viewport / content).min(1.0) } else { 1.0 };
        } else {
            issue.get_or_insert(CanvasScrollbarIssue::InvalidTargetGeometry);
        }
    }
    let length = size * track_size[index];
    let travel = track_size[index] - length;
    let start = progress * travel;
    let handle_rect = issue.is_none().then(|| {
        if travel == 0.0 { return track_rect; }
        let mut rect = track_rect;
        if index == 0 {
            rect.max[0] = if progress == 1.0 { track_rect.max[0] } else { (track_rect.min[0] + start + length).min(track_rect.max[0]) };
            rect.min[0] = if progress == 1.0 { rect.max[0] - length } else { track_rect.min[0] + start };
        } else {
            rect.min[1] = if progress == 1.0 { track_rect.min[1] } else { (track_rect.max[1] - start - length).max(track_rect.min[1]) };
            rect.max[1] = if progress == 1.0 { rect.min[1] + length } else { track_rect.max[1] - start };
        }
        rect
    });
    let adjustable = issue.is_none() && travel > 0.0 && bar.interactable && node.effective_group.effective_interactable
        && frame.clipped_screen_rect(entity).is_some();
    Some(CanvasScrollbarStatus { receiver: CanvasReceiver { entity, canvas: node.canvas }, axis: bar.axis, handle, target,
        track_rect, handle_rect, progress, size, overflow, adjustable, issue })
}

fn axis_progress(index: usize, normalized: f32) -> f32 { if index == 0 { normalized } else { 1.0 - normalized } }

/// Returns whether an actionable track point lands on its handle. The track owns both hits.
pub(crate) fn scrollbar_hit(frame: &CanvasFrame, entity: Entity, position: [f32; 2]) -> Option<bool> {
    let status = frame.scrollbar_status(entity).filter(|status| status.adjustable)?;
    let point = frame.window_to_local(entity, position)?;
    if !frame.scrollbar_contains(status, point) { return None; }
    Some(status.size > 0.0 && status.handle_rect?.contains(point.local.into()))
}

impl CanvasFrame {
    pub(crate) fn scrollbar_contains(&self, status: CanvasScrollbarStatus, point: crate::CanvasLocalPoint) -> bool {
        let Some(node) = self.node(status.receiver.entity) else { return false; };
        node.group_accepts_pointer() && point.in_view && point.in_frustum && point.in_rect && point.in_clip && status.track_rect.contains(point.local.into())
            && self.clips.contains_at(node.clip_chain, point.plane.into(), point.target)
    }
}

/// Apply one runtime input without dispatching events. The caller rebuilds and reads back the frame.
pub(crate) fn set_progress(frame: &mut CanvasFrame, world: &mut World, receiver: CanvasReceiver, progress: f32) -> bool {
    let Some(status) = frame.scrollbar_status(receiver.entity).filter(|status| status.receiver == receiver && status.adjustable) else { return false; };
    if !progress.is_finite() { return false; }
    let progress = progress.clamp(0.0, 1.0);
    if progress == status.progress || ((progress - status.progress).abs() <= 1e-6 && progress > 0.0 && progress < 1.0) { return false; }
    if !frame.active_in_world(world, receiver.entity, receiver.canvas) { return false; }
    let Some(bar) = world.get::<UiScrollbar>(receiver.entity).filter(|bar| bar.interactable && bar.axis == status.axis) else { return false; };
    if CanvasBindingSlot::ScrollbarHandle.resolve(world, receiver.entity).ok() != status.handle
        || resolve_scrollbar_scroll_rect(world, receiver.entity) != Ok(status.target) { return false; }
    if let Some(target) = status.target {
        let Some(geometry) = scrollbar_target_geometry(frame, world, target.scroll_rect) else { return false; };
        geometry.set_axis_progress(world, &mut frame.fitted_scrolls, ScrollAxis::from(status.axis), progress)
    } else {
        let changed = bar.effective_values().0 != progress;
        if changed { world.get_mut::<UiScrollbar>(receiver.entity).unwrap().value = progress; }
        changed
    }
}

/// Preserve the previous effective position on resized legacy axes without dispatching input.
pub(crate) fn sync_scrollbar_sizes(frame: &CanvasFrame, world: &mut World, bindings: &ScrollbarBindings,
    layouts: &mut HashMap<Entity, ScrollbarLegacyLayout>) -> bool
{
    let previous = std::mem::take(layouts);
    let mut changed = false;
    if bindings.axes.is_empty() { return false; }
    for entity in frame.nodes.iter().map(|node| node.entity) {
        let Some(&axes) = bindings.axes.get(&entity) else { continue; };
        let Some(geometry) = scrollbar_target_geometry(frame, world, entity) else { continue; };
        let status = geometry.status();
        if status.fitted { continue; }
        if let Some(old) = previous.get(&entity).filter(|old| old.status.receiver == status.receiver
            && old.status.viewport == status.viewport && old.status.content == status.content)
        {
            let resized = std::array::from_fn(|i| axes[i] && old.axes[i]
                && (old.status.viewport_size[i] != status.viewport_size[i] || old.status.content_size[i] != status.content_size[i]));
            let normalized = std::array::from_fn(|i| if status.overflow[i] > 0.0 { old.status.normalized_position[i] } else { i as f32 });
            changed |= geometry.sync_legacy_axes(world, normalized, resized);
        }
        layouts.insert(entity, ScrollbarLegacyLayout { status, axes });
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasRuntime, CanvasViewport};
    use me_ecs::ParentEntity;
    use me_scene::{CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, GridLayout, LayoutGroupKind, RectMask2D,
        RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiCanvas, UiImage, UiLayoutGroup};

    fn rect([x, y]: [f32; 2], size_delta: [f32; 2]) -> RectTransform {
        RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], anchored_position: [x, -y], size_delta, ..Default::default() }
    }

    fn bar(world: &mut World, parent: Entity, target: Entity, axis: ScrollbarAxis, position: [f32; 2], size: [f32; 2]) -> (Entity, Entity) {
        let bar = world.spawn((ParentEntity(parent), rect(position, size))).id();
        let handle = world.spawn((ParentEntity(bar), rect([10.0; 2], [7.0; 2]), UiImage { raycast_target: true, ..Default::default() })).id();
        world.entity_mut(bar).insert(UiScrollbar { axis, handle_rect: RuntimeCanvasEntityBinding::bind(handle),
            scroll_rect: RuntimeCanvasEntityBinding::bind(target), value: 0.25, size: 0.4, ..Default::default() });
        (bar, handle)
    }

    fn approximate(actual: f32, expected: f32) { assert!((actual - expected).abs() <= 1e-5, "{actual} != {expected}"); }

    #[test]
    fn scrollbar_same_frame_geometry_and_axis_sync() {
        for fitted in [false, true] {
            let mut world = World::new();
            let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
            let scroll = world.spawn((ParentEntity(root), rect([40.0; 2], [100.0; 2]), RectMask2D::default())).id();
            let authored_content = rect([0.0; 2], [400.0; 2]);
            let content = world.spawn((ParentEntity(scroll), authored_content)).id();
            if fitted {
                world.entity_mut(content).insert((UiLayoutGroup { kind: LayoutGroupKind::Grid(GridLayout { cell_size: [400.0; 2], ..Default::default() }), ..Default::default() },
                    ContentSizeFitter { vertical_fit: ContentFitMode::PreferredSize, ..Default::default() }));
                world.spawn((ParentEntity(content), RectTransform::default()));
            }
            world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), horizontal: true, ..Default::default() });
            let (horizontal, _) = bar(&mut world, root, scroll, ScrollbarAxis::Horizontal, [40.0, 160.0], [200.0, 24.0]);
            let (vertical, hand) = bar(&mut world, root, scroll, ScrollbarAxis::Vertical, [260.0, 40.0], [24.0, 200.0]);
            let (mirror, _) = bar(&mut world, root, scroll, ScrollbarAxis::Vertical, [335.0, 40.0], [24.0, 200.0]);
            world.spawn((ParentEntity(vertical), rect([0.0, 80.0], [24.0, 40.0]), UiButton::default(), UiImage::default()));
            let authored_handle = *world.get::<RectTransform>(hand).unwrap();
            let authored_bar = *world.get::<UiScrollbar>(vertical).unwrap();
            let view = CanvasViewport::from_target(400, 300, 1.0);
            let mut runtime = CanvasRuntime::default();
            runtime.begin_play(&mut world);
            runtime.layout_frame(&mut world, view);
            for (bar, offset, min, max) in [
                (horizontal, [150.0, 0.0], [75.0, -24.0], [125.0, 0.0]),
                (vertical, [150.0, 150.0], [0.0, -125.0], [24.0, -75.0]),
            ] {
                let status = runtime.frame().scrollbar_status(bar).unwrap();
                assert_eq!((status.progress, status.size, status.overflow, status.issue), (0.0, 0.25, 300.0, None));
                assert!(set_progress(&mut runtime.frame, &mut world, status.receiver, 0.5));
                let status = runtime.layout_frame(&mut world, view).scrollbar_status(bar).unwrap();
                assert_eq!((status.progress, status.handle_rect), (0.5, Some(CanvasRect { min, max })));
                assert_eq!(runtime.scroll_status(&world, scroll).unwrap().offset, offset);
                assert!(!set_progress(&mut runtime.frame, &mut world, status.receiver, 0.5));
            }
            assert_eq!(runtime.frame().scrollbar_handle_owner(hand), Some(vertical));
            assert_eq!(runtime.frame().scrollbar_status(mirror).unwrap().progress, 0.5);
            for (bar, point, hit) in [
                (horizontal, [40.1, 172.0], Some(false)), (horizontal, [239.9, 172.0], Some(false)), (horizontal, [240.0, 172.0], None),
                (vertical, [272.0, 40.1], Some(false)), (vertical, [272.0, 115.0], Some(true)), (vertical, [272.0, 140.0], Some(true)),
                (vertical, [272.0, 165.0], Some(false)), (vertical, [272.0, 239.9], Some(false)), (vertical, [272.0, 240.0], None),
                (vertical, [284.0, 140.0], None),
            ] {
                assert_eq!(scrollbar_hit(runtime.frame(), bar, point), hit, "point {point:?}");
                assert_eq!(runtime.frame().hit_test(point).map(|hit| hit.entity), hit.map(|_| bar));
            }
            for (height, progress, size, offset) in [(250.0, 0.5, 0.4, 75.0), (80.0, 0.0, 1.0, 0.0), (400.0, 0.0, 0.25, 0.0)] {
                if fitted {
                    world.get_mut::<UiLayoutGroup>(content).unwrap().kind = LayoutGroupKind::Grid(GridLayout { cell_size: [400.0, height], ..Default::default() });
                } else {
                    world.get_mut::<RectTransform>(content).unwrap().size_delta[1] = height;
                }
                let status = runtime.layout_frame(&mut world, view).scrollbar_status(vertical).unwrap();
                let scroll_status = runtime.scroll_status(&world, scroll).unwrap();
                assert_eq!((status.progress, status.size, status.adjustable), (progress, size, size < 1.0));
                assert_eq!((scroll_status.fitted, scroll_status.content_size[1], scroll_status.offset), (fitted, height, [150.0, offset]));
                let handle = status.handle_rect.unwrap();
                approximate(handle.size().y, 200.0 * size);
                approximate(-handle.max[1], progress * (200.0 - handle.size().y));
                assert_eq!(runtime.frame().scrollbar_status(mirror).unwrap().handle_rect, status.handle_rect);
            }
            assert_eq!(world.get::<RectTransform>(hand), Some(&authored_handle));
            assert_eq!(world.get::<UiScrollbar>(vertical), Some(&authored_bar));
            if fitted {
                assert_eq!(world.get::<RectTransform>(content), Some(&authored_content));
                assert_eq!(world.get::<ScrollRect>(scroll).unwrap().normalized_position, [0.0, 1.0]);
            }

            let clip = world.spawn((ParentEntity(root), rect([260.0, 40.0], [100.0; 2]), RectMask2D::default())).id();
            world.entity_mut(vertical).insert((ParentEntity(clip), RectTransform { rotation_degrees: 15.0, ..rect([0.0; 2], [24.0, 200.0]) }));
            let frame = runtime.layout_frame(&mut world, view);
            for (local, hit) in [([12.0, -25.0], Some(true)), ([12.0, -180.0], None)] {
                let point = frame.project_local(vertical, local).unwrap();
                let inverse = frame.window_to_local(vertical, point).unwrap();
                assert!(inverse.in_rect && inverse.in_clip == hit.is_some());
                assert_eq!(scrollbar_hit(frame, vertical, point), hit);
                assert_eq!(frame.hit_test(point).map(|hit| hit.entity), hit.map(|_| vertical));
            }

            world.get_mut::<UiScrollbar>(vertical).unwrap().scroll_rect = RuntimeCanvasEntityBinding::Missing(57);
            let broken = runtime.layout_frame(&mut world, view).scrollbar_status(vertical).unwrap();
            assert_eq!(broken.issue, Some(CanvasScrollbarIssue::TargetBinding(CanvasBindingError::Missing(57))));
            assert!(broken.handle_rect.is_none() && !broken.adjustable);
            assert_eq!(runtime.frame().scrollbar_handle_owner(hand), Some(vertical));

            let mut bar = world.get_mut::<UiScrollbar>(vertical).unwrap();
            bar.scroll_rect = RuntimeCanvasEntityBinding::Unassigned;
            bar.size = 0.0;
            let frame = runtime.layout_frame(&mut world, view);
            let independent = frame.scrollbar_status(vertical).unwrap();
            assert!(independent.adjustable && independent.target.is_none() && independent.issue.is_none());
            assert_eq!(independent.handle_rect.unwrap().size().y, 0.0);
            assert_eq!(scrollbar_hit(frame, vertical, frame.project_local(vertical, [12.0, -25.0]).unwrap()), Some(false));
        }
    }
}
