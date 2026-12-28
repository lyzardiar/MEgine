//! Slider frame overrides and input candidates shared by both Canvas hosts.

use crate::canvas::CanvasHierarchy;
use crate::canvas_scroll::{self, ScrollAxis, ScrollGesture, ScrollTarget};
use crate::{CanvasFrame, CanvasPointerSample, CanvasReceiver};
use bevy_ecs::prelude::*;
use me_base::Vec2;
use me_ecs::ParentEntity;
use me_platform::{MouseButton::Left, NavDirection};
use me_scene::{RectTransform, RuntimeCanvasEntityBinding, SliderDirection, SliderValues, UiCanvas, UiImage, UiSlider, normalize_slider, normalize_state_color};
use me_ui::pointer::{PointerAction, SelectableVisualState};
use std::collections::HashMap;

const TRACK_EPSILON: f64 = 1e-5;
const DRAG_THRESHOLD_PX: f32 = 6.0;

fn axis(direction: SliderDirection) -> usize {
    usize::from(matches!(direction, SliderDirection::BottomToTop | SliderDirection::TopToBottom))
}

fn reversed(direction: SliderDirection) -> bool {
    matches!(direction, SliderDirection::RightToLeft | SliderDirection::TopToBottom)
}

fn ancestry(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
    std::iter::successors(Some(entity), |&entity| world.get::<ParentEntity>(entity).map(|parent| parent.0))
        .take(world.entities().len() as usize)
}

fn canvas_of(world: &World, entity: Entity) -> Option<Entity> {
    ancestry(world, entity).find(|&entity| world.get::<UiCanvas>(entity).is_some())
}

fn binding_target(world: &World, receiver: CanvasReceiver, binding: RuntimeCanvasEntityBinding) -> Option<Entity> {
    let target = binding.resolve(world)?;
    (canvas_of(world, target) == Some(receiver.canvas) && ancestry(world, target).skip(1).any(|entity| entity == receiver.entity)).then_some(target)
}

fn derive_rect(mut rect: RectTransform, direction: SliderDirection, normalized: f32, handle: bool) -> RectTransform {
    let along = axis(direction);
    let reverse = reversed(direction);
    let anchor = if reverse { 1.0 - normalized } else { normalized };
    rect.anchor_min = [0.0; 2];
    rect.anchor_max = [1.0; 2];
    if handle || reverse { rect.anchor_min[along] = anchor; }
    if handle || !reverse { rect.anchor_max[along] = anchor; }
    rect.anchored_position[along] = 0.0;
    rect
}

/// Collect once per rebuild. Use the same spec for both local and legacy root-space solves.
pub(crate) fn slider_rects(world: &World, hierarchy: &CanvasHierarchy) -> HashMap<Entity, RectTransform> {
    let Some(mut query) = world.try_query::<(Entity, &UiSlider)>() else { return HashMap::new(); };
    let mut sliders: Vec<_> = query.iter(world).filter(|(entity, _)| hierarchy.is_active(*entity)).collect();
    me_base::sort::sort_unstable_by_key(&mut sliders, |(entity, _)| entity.to_bits());
    let mut rects = HashMap::new();
    for (entity, slider) in sliders {
        let Some(canvas) = canvas_of(world, entity) else { continue; };
        let receiver = CanvasReceiver { entity, canvas };
        let normalized = slider.effective_values().normalized;
        // With overlapping authored bindings, prefer the first owner and its handle.
        for (binding, handle) in [(slider.handle_rect, true), (slider.fill_rect, false)] {
            let Some(target) = binding_target(world, receiver, binding).filter(|&target| hierarchy.is_active(target)) else { continue; };
            let Some(rect) = world.get::<RectTransform>(target) else { continue; };
            rects.entry(target).or_insert_with(|| derive_rect(*rect, slider.direction, normalized, handle));
        }
    }
    rects
}

fn state_tint(slider: &UiSlider, state: SelectableVisualState) -> [f32; 4] {
    let (authored, fallback) = match state {
        SelectableVisualState::Normal => (slider.normal_color, [1.0; 4]),
        SelectableVisualState::Hovered => (slider.hovered_color, [0.92, 0.95, 1.0, 1.0]),
        SelectableVisualState::Pressed => (slider.pressed_color, [0.76, 0.80, 0.88, 1.0]),
        SelectableVisualState::Focused => (slider.focused_color, [0.88, 0.94, 1.0, 1.0]),
        SelectableVisualState::Disabled => (slider.disabled_color, [0.55, 0.55, 0.58, 0.65]),
    };
    normalize_state_color(authored, fallback)
}

/// Collect draw-time multipliers, keyed by bound image. Multiply the current image color in extraction.
pub(crate) fn slider_tints(frame: &CanvasFrame, world: &World, mut state: impl FnMut(Entity, &UiSlider) -> SelectableVisualState) -> HashMap<Entity, [f32; 4]> {
    let mut tints = HashMap::new();
    for node in &frame.nodes {
        let Some(slider) = world.get::<UiSlider>(node.entity) else { continue; };
        let receiver = CanvasReceiver { entity: node.entity, canvas: node.canvas };
        if !frame.active_in_world(world, node.entity, node.canvas) { continue; }
        let Some(target) = binding_target(world, receiver, slider.target_graphic) else { continue; };
        if world.get::<UiImage>(target).is_none() || !frame.active_in_world(world, target, node.canvas) { continue; }
        tints.entry(target).or_insert_with(|| state_tint(slider, state(node.entity, slider)));
    }
    tints
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SliderValueChange {
    pub receiver: CanvasReceiver,
    pub previous: f32,
    pub value: f32,
}

fn change(receiver: CanvasReceiver, slider: &UiSlider, values: SliderValues, raw: f32) -> Option<SliderValueChange> {
    let previous = values.effective_value;
    let value = normalize_slider(slider.min_value, slider.max_value, slider.whole_numbers, raw, slider.step_size).effective_value;
    // Leave the material-change threshold to frame-end coalescing.
    (previous != value).then_some(SliderValueChange { receiver, previous, value })
}

fn enabled_slider<'a>(frame: &CanvasFrame, world: &'a World, receiver: CanvasReceiver) -> Option<&'a UiSlider> {
    if !frame.group_interactable(receiver.entity) { return None; }
    let slider = world.get::<UiSlider>(receiver.entity).filter(|slider| slider.interactable)?;
    (frame.active_in_world(world, receiver.entity, receiver.canvas) && frame.clipped_screen_rect(receiver.entity).is_some()).then_some(slider)
}

pub(crate) fn slider_semantic_change(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, value: Option<f64>, step_direction: f64) -> Option<SliderValueChange> {
    let slider = enabled_slider(frame, world, receiver)?;
    let values = slider.effective_values();
    let raw = value.unwrap_or_else(|| f64::from(values.effective_value) + f64::from(values.effective_step) * step_direction);
    let raw = raw.clamp(f64::from(values.effective_min), f64::from(values.effective_max));
    change(receiver, slider, values, raw as f32)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SliderProjection {
    receiver: CanvasReceiver,
    view_id: u64,
    track: Entity,
    handle: Option<Entity>,
    direction: SliderDirection,
}

impl SliderProjection {
    fn resolve(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, slider: &UiSlider) -> Option<Self> {
        let view_id = frame.view().filter(|view| view.viewport.is_valid())?.id;
        let bound_node = |binding| {
            let entity = binding_target(world, receiver, binding)?;
            (frame.node(entity).is_some() && frame.active_in_world(world, entity, receiver.canvas)).then_some(entity)
        };
        let track_of = |entity| {
            let parent = world.get::<ParentEntity>(entity)?.0;
            frame.node(parent).is_some_and(|node| node.canvas == receiver.canvas && frame.active_in_world(world, parent, receiver.canvas)).then_some(parent)
        };
        let handle = bound_node(slider.handle_rect);
        let track = handle.and_then(track_of).or_else(|| bound_node(slider.fill_rect).and_then(track_of)).unwrap_or(receiver.entity);
        Some(Self { receiver, view_id, track, handle, direction: slider.direction })
    }

    fn handle_contains(self, frame: &CanvasFrame, position: [f32; 2]) -> bool {
        self.handle.and_then(|handle| frame.window_to_local(handle, position))
            .is_some_and(|point| point.in_view && point.in_frustum && point.in_rect && point.in_clip)
    }

    fn axis_limits(self, frame: &CanvasFrame) -> [f64; 2] {
        let rect = frame.node(self.track).expect("resolved Slider track").local_rect;
        let along = axis(self.direction);
        let limits = [f64::from(rect.min[along]), f64::from(rect.max[along])];
        if reversed(self.direction) { [limits[1], limits[0]] } else { limits }
    }

    fn coordinate(self, frame: &CanvasFrame, position: [f32; 2]) -> Option<f64> {
        Some(f64::from(frame.window_to_local(self.track, position)?.local[axis(self.direction)]))
    }

    fn physical_axis(self, frame: &CanvasFrame) -> Vec2 {
        let viewport = frame.view().expect("resolved Slider view").viewport;
        let rect = frame.node(self.track).expect("resolved Slider track").local_rect;
        let along = axis(self.direction);
        let mut end = rect.min;
        end[along] = rect.max[along];
        let project = |local| viewport.target_to_window(frame.project_local(self.track, local)?).map(Vec2::from_array);
        project(rect.min).zip(project(end)).and_then(|(start, end)| (end - start).try_normalize())
            .unwrap_or(if along == 0 { Vec2::X } else { Vec2::Y })
    }

    fn value_at(self, frame: &CanvasFrame, slider: &UiSlider, position: [f32; 2], grab_offset: f64) -> Option<SliderValueChange> {
        let values = slider.effective_values();
        let [from, to] = self.axis_limits(frame);
        if (to - from).abs() <= TRACK_EPSILON || values.effective_max <= values.effective_min { return None; }
        let coordinate = self.coordinate(frame, position)?;
        let t = ((coordinate - grab_offset - from) / (to - from)).clamp(0.0, 1.0);
        let min = f64::from(values.effective_min);
        let span = f64::from(values.effective_max) - min;
        change(self.receiver, slider, values, (min + t * span) as f32)
    }
}

#[derive(Default)]
enum SliderGesture {
    #[default]
    Idle,
    Pending { projection: SliderProjection, origin: [f32; 2], parallel: Vec2, scroll: Vec<ScrollTarget> },
    Drag { projection: SliderProjection, grab_offset: f64, last: [f32; 2] },
    Suppressed,
}

/// Keep one alongside each routed pointer's existing ScrollGesture.
#[derive(Default)]
pub(crate) struct SliderPointer {
    gesture: SliderGesture,
}

pub(crate) struct SliderScrollHandoff {
    pub gesture: ScrollGesture,
    /// Use as the starting point of the first ScrollRect drag delta.
    pub origin: [f32; 2],
}

#[derive(Default)]
pub(crate) struct SliderPointerResult {
    pub consumed: bool,
    pub change: Option<SliderValueChange>,
    pub handoff: Option<SliderScrollHandoff>,
    pub cancelled: Option<CanvasReceiver>,
}

fn scroll_axis(direction: SliderDirection) -> ScrollAxis {
    if axis(direction) == 0 { ScrollAxis::Vertical } else { ScrollAxis::Horizontal }
}

impl SliderPointer {
    fn projection(&self) -> Option<SliderProjection> {
        match &self.gesture {
            SliderGesture::Pending { projection, .. } | SliderGesture::Drag { projection, .. } => Some(*projection),
            _ => None,
        }
    }

    pub(crate) fn pressed_receiver(&self) -> Option<CanvasReceiver> { Some(self.projection()?.receiver) }

    pub(crate) fn captured_receiver(&self) -> Option<CanvasReceiver> {
        if let SliderGesture::Drag { projection, .. } = &self.gesture { Some(projection.receiver) } else { None }
    }

    /// Consume the remaining sequence through Left Up after a path invalidation.
    pub(crate) fn cancel(&mut self) -> Option<CanvasReceiver> {
        let receiver = self.pressed_receiver()?;
        self.gesture = SliderGesture::Suppressed;
        Some(receiver)
    }

    pub(crate) fn revalidate(&mut self, frame: &CanvasFrame, world: &World) -> Option<CanvasReceiver> {
        let Some(projection) = self.projection() else { return None; };
        let current = frame.group_accepts_pointer(projection.receiver.entity).then(|| enabled_slider(frame, world, projection.receiver)).flatten()
            .and_then(|slider| SliderProjection::resolve(frame, world, projection.receiver, slider));
        if current == Some(projection) { None } else { self.cancel() }
    }

    /// Call for a fresh left press after hit routing, before the generic ScrollRect press path.
    pub(crate) fn press(&mut self, frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, sample: CanvasPointerSample) -> SliderPointerResult {
        if sample.action != PointerAction::Press(Left) || !matches!(self.gesture, SliderGesture::Idle) || !frame.group_accepts_pointer(receiver.entity) { return SliderPointerResult::default(); }
        let (Some(position), Some(slider)) = (sample.position.filter(|p| p.iter().all(|v| v.is_finite())), enabled_slider(frame, world, receiver)) else {
            return SliderPointerResult::default();
        };
        let Some(projection) = SliderProjection::resolve(frame, world, receiver, slider) else { return SliderPointerResult::default(); };
        let mut result = SliderPointerResult { consumed: true, ..Default::default() };
        if projection.handle_contains(frame, position) {
            let values = slider.effective_values();
            let [from, to] = projection.axis_limits(frame);
            let anchor = from + f64::from(values.normalized) * (to - from);
            let grab_offset = projection.coordinate(frame, position).map_or(0.0, |q| q - anchor);
            self.gesture = SliderGesture::Drag { projection, grab_offset, last: position };
        } else {
            let orthogonal = scroll_axis(slider.direction);
            let scroll: Vec<_> = canvas_scroll::candidates(frame, world, receiver.entity, position).into_iter()
                .filter(|&target| target.receiver.entity != receiver.entity && canvas_scroll::pointer_geometry(frame, world, target).is_some_and(|geometry| geometry.supports(orthogonal)))
                .collect();
            if scroll.is_empty() {
                self.gesture = SliderGesture::Drag { projection, grab_offset: 0.0, last: position };
                result.change = projection.value_at(frame, slider, position, 0.0);
            } else {
                self.gesture = SliderGesture::Pending { projection, origin: position, parallel: projection.physical_axis(frame), scroll };
            }
        }
        result
    }

    /// Call before generic pointer routing. A consumed sample stays out of child and game input.
    pub(crate) fn route(&mut self, frame: &CanvasFrame, world: &World, sample: CanvasPointerSample, threshold_scale: f32) -> SliderPointerResult {
        if sample.action.cancels_capture() {
            let cancelled = self.cancel();
            self.gesture = SliderGesture::Idle;
            return SliderPointerResult { consumed: cancelled.is_some() && sample.action == PointerAction::Cancel, cancelled, ..Default::default() };
        }
        let release = sample.action == PointerAction::Release(Left);
        let cancelled = self.revalidate(frame, world);
        let mut result = SliderPointerResult { consumed: !matches!(self.gesture, SliderGesture::Idle), cancelled, ..Default::default() };
        if let Some(position) = sample.position.filter(|p| p.iter().all(|v| v.is_finite()))
            && matches!(sample.action, PointerAction::Move | PointerAction::Release(Left))
        {
            match &mut self.gesture {
                SliderGesture::Pending { projection, origin, parallel, scroll } => {
                    let delta = Vec2::from_array(position) - Vec2::from_array(*origin);
                    let orthogonal = scroll_axis(projection.direction);
                    let mut scrolls = scroll.iter().filter_map(|&target| canvas_scroll::pointer_geometry(frame, world, target)).filter(|geometry| geometry.supports(orthogonal));
                    let nearest = scrolls.next();
                    let distance = delta.length();
                    let crossed = |threshold: f32| distance.is_finite() && distance > 0.0 && distance >= threshold * threshold_scale;
                    let perpendicular = parallel.perp_dot(delta).abs() > parallel.dot(delta).abs();
                    let handoff = perpendicular.then(|| nearest.into_iter().chain(scrolls).find(|geometry| crossed(geometry.threshold()))).flatten();
                    if let Some(geometry) = handoff {
                        let gesture = if geometry.can_drag(orthogonal) { ScrollGesture::Drag { target: geometry.target, axis: orthogonal } } else { ScrollGesture::Suppressed };
                        result.handoff = Some(SliderScrollHandoff { gesture, origin: *origin });
                        result.cancelled = Some(projection.receiver);
                        self.gesture = SliderGesture::Idle;
                    } else if release || ((!perpendicular || nearest.is_none()) && crossed(nearest.map_or(DRAG_THRESHOLD_PX, |geometry| geometry.threshold()))) {
                        let slider = world.get::<UiSlider>(projection.receiver.entity).expect("validated Slider");
                        result.change = projection.value_at(frame, slider, position, 0.0);
                        self.gesture = SliderGesture::Drag { projection: *projection, grab_offset: 0.0, last: position };
                    }
                }
                SliderGesture::Drag { projection, grab_offset, last } if *last != position => {
                    let slider = world.get::<UiSlider>(projection.receiver.entity).expect("validated Slider");
                    result.change = projection.value_at(frame, slider, position, *grab_offset);
                    *last = position;
                }
                _ => {}
            }
        }
        if release { self.gesture = SliderGesture::Idle; }
        result
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SliderNavInput {
    Direction(NavDirection),
    Home,
    End,
    Submit,
}

#[derive(Default)]
pub(crate) struct SliderNavResult {
    pub consumed: bool,
    pub change: Option<SliderValueChange>,
}

/// Call for the eligible focused control, with direction already quantized and repeated by navigation.
pub(crate) fn slider_nav(frame: &CanvasFrame, world: &World, receiver: CanvasReceiver, input: SliderNavInput) -> SliderNavResult {
    let Some(slider) = enabled_slider(frame, world, receiver) else { return SliderNavResult::default(); };
    let values = slider.effective_values();
    let raw = match input {
        SliderNavInput::Home => values.effective_min,
        SliderNavInput::End => values.effective_max,
        SliderNavInput::Submit => return SliderNavResult { consumed: true, change: None },
        SliderNavInput::Direction(direction) => {
            let (along, positive) = match direction {
                NavDirection::Left => (0, false),
                NavDirection::Right => (0, true),
                NavDirection::Down => (1, false),
                NavDirection::Up => (1, true),
            };
            if along != axis(slider.direction) { return SliderNavResult::default(); }
            let step = f64::from(values.effective_step);
            let step = if positive != reversed(slider.direction) { step } else { -step };
            (f64::from(values.effective_value) + step) as f32
        }
    };
    SliderNavResult { consumed: true, change: change(receiver, slider, values, raw) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CanvasView, layout_frame, rect_spec};
    use me_ecs::SceneActive;
    use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, ScrollRect};
    use me_ui::rect_layout::CanvasViewport;
    use SliderDirection::*;

    struct Fixture {
        world: World,
        receiver: CanvasReceiver,
        track: Entity,
        handle: Entity,
        fill: Entity,
        scroll: Option<Entity>,
        view: CanvasView,
    }

    impl Fixture {
        fn new(direction: SliderDirection, scroll: bool) -> Self {
            let mut world = World::new();
            let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
            let scroll = scroll.then(|| {
                let viewport = world.spawn((ParentEntity(canvas), RectTransform { size_delta: [230.0, 230.0], ..Default::default() }, RectMask2D::default())).id();
                let content = world.spawn((ParentEntity(viewport), RectTransform { size_delta: [370.0, 370.0], ..Default::default() })).id();
                world.entity_mut(viewport).insert(ScrollRect {
                    content: RuntimeCanvasEntityBinding::bind(content), horizontal: axis(direction) == 1, vertical: axis(direction) == 0, ..Default::default()
                });
                (viewport, content)
            });
            let entity = world.spawn((ParentEntity(scroll.map_or(canvas, |(_, content)| content)), RectTransform { size_delta: [200.0; 2], ..Default::default() })).id();
            let track = world.spawn((ParentEntity(entity), RectTransform { anchor_min: [0.0; 2], anchor_max: [1.0; 2], size_delta: [0.0; 2], ..Default::default() })).id();
            let mut handle_rect = RectTransform { size_delta: [0.0; 2], ..Default::default() };
            handle_rect.size_delta[axis(direction)] = 20.0;
            let handle = world.spawn((ParentEntity(track), handle_rect, UiImage { color: [0.94, 0.96, 1.0, 1.0], ..Default::default() })).id();
            let fill = world.spawn((ParentEntity(track), RectTransform { size_delta: [0.0; 2], ..Default::default() })).id();
            world.entity_mut(entity).insert(UiSlider {
                direction, value: 0.25, step_size: 0.25, fill_rect: RuntimeCanvasEntityBinding::bind(fill),
                handle_rect: RuntimeCanvasEntityBinding::bind(handle), target_graphic: RuntimeCanvasEntityBinding::bind(handle), ..Default::default()
            });
            Self {
                world, receiver: CanvasReceiver { entity, canvas }, track, handle, fill, scroll: scroll.map(|(viewport, _)| viewport),
                view: CanvasView::new(4, CanvasViewport::from_target(400, 400, 2.0), None),
            }
        }

        fn frame(&mut self) -> CanvasFrame { layout_frame(&mut self.world, self.view) }

        fn edit(&mut self) -> Mut<'_, UiSlider> { self.world.get_mut(self.receiver.entity).unwrap() }

        fn press(&self, ptr: &mut SliderPointer, frame: &CanvasFrame, position: [f32; 2]) -> SliderPointerResult {
            ptr.press(frame, &self.world, self.receiver, sample(PointerAction::Press(Left), position))
        }

        fn route(&self, ptr: &mut SliderPointer, frame: &CanvasFrame, action: PointerAction, position: [f32; 2]) -> SliderPointerResult {
            ptr.route(frame, &self.world, sample(action, position), 1.0)
        }

        fn nav(&self, frame: &CanvasFrame, input: SliderNavInput) -> SliderNavResult { slider_nav(frame, &self.world, self.receiver, input) }
    }

    fn sample(action: PointerAction, position: [f32; 2]) -> CanvasPointerSample {
        CanvasPointerSample { pointer_id: crate::MOUSE_POINTER_ID, action, position: Some(position), time: 0 }
    }

    fn plus([x, y]: [f32; 2], dx: f32, dy: f32) -> [f32; 2] { [x + dx, y + dy] }

    fn point(frame: &CanvasFrame, entity: Entity, local: [f32; 2]) -> [f32; 2] {
        frame.view().unwrap().viewport.target_to_window(frame.project_local(entity, local).unwrap()).unwrap()
    }

    fn near(a: f32, b: f32) { assert!((a - b).abs() <= 1e-6, "{a} != {b}"); }

    #[test]
    fn slider_four_way_projection_and_navigation() {
        for (direction, local, forward, backward, orthogonal, anchors) in [
            (LeftToRight, [50.0, 0.0], NavDirection::Right, NavDirection::Left, NavDirection::Down, [0.25, 0.5]),
            (RightToLeft, [-50.0, 0.0], NavDirection::Left, NavDirection::Right, NavDirection::Up, [0.75, 0.5]),
            (BottomToTop, [0.0, 50.0], NavDirection::Up, NavDirection::Down, NavDirection::Left, [0.5, 0.25]),
            (TopToBottom, [0.0, -50.0], NavDirection::Down, NavDirection::Up, NavDirection::Right, [0.5, 0.75]),
        ] {
            let mut f = Fixture::new(direction, false);
            let authored = *f.world.get::<RectTransform>(f.handle).unwrap();
            let frame = f.frame();
            let handle = frame.node(f.handle).unwrap().logical_rect;
            let track = frame.node(f.track).unwrap().logical_rect;
            let along = axis(direction);
            near((handle.min[along] + handle.size()[along] * 0.5 - track.min[along]) / track.size()[along], anchors[along]);
            near(frame.node(f.fill).unwrap().local_rect.size()[along] / track.size()[along], 0.25);
            assert_eq!(rect_spec(f.world.get::<RectTransform>(f.handle).unwrap()), rect_spec(&authored));
            let mut pointer = SliderPointer::default();
            let position = point(&frame, f.track, local);
            let press = f.press(&mut pointer, &frame, position);
            assert!(press.consumed);
            near(press.change.unwrap().value, 0.75);
            assert_eq!(pointer.captured_receiver(), Some(f.receiver));
            assert_eq!(f.nav(&frame, SliderNavInput::Direction(forward)).change.unwrap().value, 0.5);
            assert_eq!(f.nav(&frame, SliderNavInput::Direction(backward)).change.unwrap().value.to_bits(), 0);
            assert!(!f.nav(&frame, SliderNavInput::Direction(orthogonal)).consumed);
            assert!(f.nav(&frame, SliderNavInput::Submit).consumed);
            assert_eq!(f.nav(&frame, SliderNavInput::Home).change.unwrap().value, 0.0);
            assert_eq!(f.nav(&frame, SliderNavInput::End).change.unwrap().value, 1.0);
            f.edit().value = 1.0;
            let limit = f.nav(&frame, SliderNavInput::Direction(forward));
            assert!(limit.consumed && limit.change.is_none());
        }
    }

    #[test]
    fn slider_grab_offset_and_candidate_coalescing() {
        let mut f = Fixture::new(LeftToRight, false);
        let frame = f.frame();
        let mut pointer = SliderPointer::default();
        let edge = point(&frame, f.handle, [8.0, 0.0]);
        let press = f.press(&mut pointer, &frame, edge);
        assert!(press.consumed && press.change.is_none());
        assert!(f.route(&mut pointer, &frame, PointerAction::Move, edge).change.is_none());

        let pixels_per_step = point(&frame, f.handle, [28.0, 0.0])[0] - edge[0];
        let first = f.route(&mut pointer, &frame, PointerAction::Move, plus(edge, pixels_per_step, 0.0)).change.unwrap();
        assert_eq!(first.receiver, f.receiver);
        near(first.previous, 0.25);
        near(first.value, 0.35);
        f.edit().value = first.value;
        let last = f.route(&mut pointer, &frame, PointerAction::Move, plus(edge, 2.0 * pixels_per_step, 0.0)).change.unwrap();
        assert_eq!(last.previous, first.value);
        near(last.value, 0.45);
        f.edit().value = last.value;
        let up = f.route(&mut pointer, &frame, PointerAction::Release(Left), plus(edge, 2.0 * pixels_per_step, 0.0));
        assert!(up.consumed && up.change.is_none() && pointer.captured_receiver().is_none());
        let mut slider = f.edit();
        slider.step_size = 2e-7;
        let tiny = f.nav(&frame, SliderNavInput::Direction(NavDirection::Right)).change.unwrap();
        assert!(tiny.value > tiny.previous && tiny.value - tiny.previous < 1e-6);
    }

    #[test]
    fn slider_scroll_arbitration_at_six_physical_pixels() {
        for direction in [LeftToRight, BottomToTop] {
            let mut f = Fixture::new(direction, true);
            f.view.viewport.window_slot.width = 300.0;
            f.view.viewport.window_slot.height = 300.0;
            let frame = f.frame();
            let origin = point(&frame, f.track, [0.0; 2]);
            let mut pointer = SliderPointer::default();
            let press = f.press(&mut pointer, &frame, origin);
            assert!(press.consumed && press.change.is_none());
            assert_eq!(pointer.pressed_receiver(), Some(f.receiver));
            assert_eq!(pointer.captured_receiver(), None);
            let across = |distance: f32| if axis(direction) == 0 { plus(origin, 0.0, -distance) } else { plus(origin, -distance, 0.0) };
            let waiting = f.route(&mut pointer, &frame, PointerAction::Move, across(5.875));
            assert!(waiting.change.is_none() && waiting.handoff.is_none());
            let handoff = f.route(&mut pointer, &frame, PointerAction::Move, across(6.0));
            assert!(handoff.consumed && handoff.change.is_none() && pointer.pressed_receiver().is_none());
            assert_eq!(handoff.cancelled, Some(f.receiver));
            let transfer = handoff.handoff.unwrap();
            assert_eq!(transfer.origin, origin);
            assert!(matches!(transfer.gesture, ScrollGesture::Drag { target, axis } if Some(target.receiver.entity) == f.scroll && axis == scroll_axis(direction)));

            assert!(f.press(&mut pointer, &frame, origin).change.is_none());
            let tied = f.route(&mut pointer, &frame, PointerAction::Move, plus(origin, 5.0, -5.0));
            assert!(tied.change.is_some() && tied.handoff.is_none());
            assert_eq!(pointer.captured_receiver(), Some(f.receiver));
            f.route(&mut pointer, &frame, PointerAction::Release(Left), origin);

            assert!(f.press(&mut pointer, &frame, origin).change.is_none());
            let tap = f.route(&mut pointer, &frame, PointerAction::Release(Left), origin);
            near(tap.change.unwrap().value, 0.5);
            assert!(pointer.pressed_receiver().is_none());

            let handle = point(&frame, f.handle, [0.0; 2]);
            assert!(f.press(&mut pointer, &frame, handle).change.is_none());
            assert_eq!(pointer.captured_receiver(), Some(f.receiver));
        }
    }

    #[test]
    fn slider_touch_handoff_scales_with_dpi() {
        let mut f = Fixture::new(LeftToRight, true);
        let frame = f.frame();
        let origin = point(&frame, f.track, [0.0; 2]);
        let mut pointer = SliderPointer::default();
        let touch = |action, dy: f32| CanvasPointerSample { pointer_id: 1, ..sample(action, plus(origin, 0.0, -dy)) };
        assert!(pointer.press(&frame, &f.world, f.receiver, touch(PointerAction::Press(Left), 0.0)).consumed);
        let dpi = f.view.viewport.dpi_scale;
        let waiting = pointer.route(&frame, &f.world, touch(PointerAction::Move, 11.875), dpi);
        assert!(waiting.handoff.is_none() && waiting.change.is_none());
        let handoff = pointer.route(&frame, &f.world, touch(PointerAction::Move, 12.0), dpi);
        assert_eq!(handoff.cancelled, Some(f.receiver));
        assert!(matches!(handoff.handoff.unwrap().gesture, ScrollGesture::Drag { target, .. } if Some(target.receiver.entity) == f.scroll));
    }

    #[test]
    fn slider_uses_parent_drag_threshold_for_mouse_and_touch() {
        for (id, scale) in [(crate::MOUSE_POINTER_ID, 1.0), (1, 2.0)] {
            for (threshold, below, above) in [(24.0, 8.0, 25.0), (3.0, 2.0, 4.0), (6.0, 5.0, 6.0)] {
                let mut f = Fixture::new(LeftToRight, true);
                f.world.get_mut::<ScrollRect>(f.scroll.unwrap()).unwrap().drag_threshold_px = threshold;
                let frame = f.frame();
                let origin = point(&frame, f.track, [0.0; 2]);
                let pointer_sample = |action, dx, dy| CanvasPointerSample { pointer_id: id, ..sample(action, plus(origin, dx * scale, dy * scale)) };
                let press = pointer_sample(PointerAction::Press(Left), 0.0, 0.0);
                let mut pointer = SliderPointer::default();

                assert!(pointer.press(&frame, &f.world, f.receiver, press).change.is_none());
                for (dx, dy) in [(below, 0.0), (0.0, -below)] {
                    let waiting = pointer.route(&frame, &f.world, pointer_sample(PointerAction::Move, dx, dy), scale);
                    assert!(waiting.consumed && waiting.change.is_none() && waiting.handoff.is_none());
                    assert!(pointer.captured_receiver().is_none());
                }
                let tap = pointer.route(&frame, &f.world, pointer_sample(PointerAction::Release(Left), 0.0, -below), scale);
                near(tap.change.unwrap().value, 0.5);
                assert!(tap.handoff.is_none() && pointer.pressed_receiver().is_none());

                for action in [PointerAction::Move, PointerAction::Release(Left)] {
                    assert!(pointer.press(&frame, &f.world, f.receiver, press).change.is_none());
                    let handoff = pointer.route(&frame, &f.world, pointer_sample(action, 0.0, -above), scale);
                    assert!(handoff.consumed && handoff.change.is_none() && pointer.pressed_receiver().is_none());
                    assert_eq!(handoff.cancelled, Some(f.receiver));
                    assert!(matches!(handoff.handoff.unwrap().gesture, ScrollGesture::Drag { target, .. } if Some(target.receiver.entity) == f.scroll));
                }
            }
        }
    }

    #[test]
    fn slider_nested_drag_threshold_prioritizes_first_matching_scroll() {
        let mut f = Fixture::new(LeftToRight, true);
        let inner = f.scroll.unwrap();
        let outer = f.world.spawn((ParentEntity(f.receiver.canvas), RectTransform { size_delta: [300.0; 2], ..Default::default() }, RectMask2D::default())).id();
        let content = f.world.spawn((ParentEntity(outer), RectTransform { size_delta: [380.0; 2], ..Default::default() })).id();
        f.world.entity_mut(outer).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), drag_threshold_px: 12.0, ..Default::default() });
        f.world.entity_mut(inner).insert(ParentEntity(content));
        f.world.get_mut::<ScrollRect>(inner).unwrap().drag_threshold_px = 24.0;
        let frame = f.frame();
        let origin = point(&frame, f.track, [0.0; 2]);
        for (distance, expected) in [(13.0, outer), (25.0, inner)] {
            let mut pointer = SliderPointer::default();
            assert!(f.press(&mut pointer, &frame, origin).change.is_none());
            let handoff = f.route(&mut pointer, &frame, PointerAction::Move, plus(origin, 0.0, -distance)).handoff.unwrap();
            assert!(matches!(handoff.gesture, ScrollGesture::Drag { target, .. } if target.receiver.entity == expected));
        }
    }

    #[test]
    fn slider_cancelled_path_suppresses_release_and_disabled_input() {
        for reason in 0..6 {
            let mut f = Fixture::new(LeftToRight, false);
            let mut frame = f.frame();
            let mut pointer = SliderPointer::default();
            let origin = point(&frame, f.handle, [0.0; 2]);
            assert!(f.press(&mut pointer, &frame, origin).consumed);
            match reason {
                0 => f.edit().interactable = false,
                1 => { f.world.entity_mut(f.receiver.canvas).insert(SceneActive(false)); }
                2 => { f.world.despawn(f.handle); }
                3 => { f.view.viewport = CanvasViewport::from_target(0, 0, 1.0); frame = f.frame(); }
                4 => { f.view.id += 1; frame = f.frame(); }
                _ => { f.world.get_mut::<RectTransform>(f.receiver.entity).unwrap().anchored_position = [600.0, 0.0]; frame = f.frame(); }
            }
            assert_eq!(pointer.revalidate(&frame, &f.world), Some(f.receiver));
            assert!(pointer.pressed_receiver().is_none() && pointer.captured_receiver().is_none());
            let up = f.route(&mut pointer, &frame, PointerAction::Release(Left), origin);
            assert!(up.consumed && up.change.is_none() && up.handoff.is_none());
            if reason == 0 {
                assert!(!f.press(&mut pointer, &frame, origin).consumed);
                assert!(!f.nav(&frame, SliderNavInput::End).consumed);
            }
        }
        let mut f = Fixture::new(LeftToRight, true);
        let frame = f.frame();
        let origin = point(&frame, f.track, [0.0; 2]);
        let mut pointer = SliderPointer::default();
        assert!(f.press(&mut pointer, &frame, origin).change.is_none());
        let cancel = f.route(&mut pointer, &frame, PointerAction::Cancel, origin);
        assert_eq!(cancel.cancelled, Some(f.receiver));
        assert!(cancel.consumed && cancel.change.is_none());
    }

    #[test]
    fn slider_zero_span_and_tint_fallback() {
        let mut f = Fixture::new(LeftToRight, false);
        f.edit().min_value = 5.0;
        f.edit().max_value = 5.0;
        let frame = f.frame();
        let origin = point(&frame, f.track, [0.0; 2]);
        let mut pointer = SliderPointer::default();
        let press = f.press(&mut pointer, &frame, origin);
        assert!(press.consumed && press.change.is_none());
        assert!(f.route(&mut pointer, &frame, PointerAction::Move, plus(origin, 40.0, 0.0)).change.is_none());
        let key = f.nav(&frame, SliderNavInput::End);
        assert!(key.consumed && key.change.is_none());

        *f.edit() = UiSlider { min_value: -1.0, max_value: 1.0, value: 1.0, whole_numbers: true, ..f.edit().clone() };
        let mut pointer = SliderPointer::default();
        let towards_negative_zero = point(&frame, f.track, [-20.0, 0.0]);
        assert_eq!(f.press(&mut pointer, &frame, towards_negative_zero).change.unwrap().value.to_bits(), 0);

        let authored = f.world.get::<UiImage>(f.handle).unwrap().color;
        let cases = [
            ((false, false, false), [1.0; 4]), ((false, false, true), [0.92, 0.95, 1.0, 1.0]),
            ((false, true, true), [0.88, 0.94, 1.0, 1.0]), ((true, true, true), [0.76, 0.80, 0.88, 1.0]),
        ];
        for ((pressed, focused, hovered), tint) in cases {
            assert_eq!(slider_tints(&frame, &f.world, |_, slider| SelectableVisualState::resolve(slider.interactable, pressed, focused, hovered))[&f.handle], tint);
        }
        f.edit().interactable = false;
        f.edit().disabled_color = [f32::NAN, f32::INFINITY, 3.0, -2.0];
        let tint = slider_tints(&frame, &f.world, |_, slider| SelectableVisualState::resolve(slider.interactable, true, true, true));
        assert_eq!(tint[&f.handle], [0.55, 0.55, 1.0, 0.0]);
        assert_eq!(f.world.get::<UiImage>(f.handle).unwrap().color, authored);
    }
}
