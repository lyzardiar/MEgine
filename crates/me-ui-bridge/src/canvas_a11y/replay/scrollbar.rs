//! Scrollbar observations and scene changes for the two no-window replay hosts.

use crate::{CanvasFrame, CanvasPointerEvent, CanvasRuntime, CanvasScrollbarIssue, MOUSE_POINTER_ID};
use bevy_ecs::prelude::{Entity, Resource, World};
use me_scene::{CanvasBindingError, RectTransform, SceneActive, SceneOp, ScrollRect, TransactionBatch, TransactionLog, UiLayoutElement, scene_record_id};
use me_ui::{UiRect, rect_layout::CanvasRect};
use serde::{Deserialize, Serialize};

#[derive(Default, Resource)]
pub struct ScrollbarReplayTrace {
    pointers: Vec<Pointer>,
    cancels: Vec<Pointer>,
}

#[derive(Serialize)]
struct Pointer {
    pointer: u64,
    action: String,
    hit: Option<u64>,
    receiver: Option<u64>,
    capture: Option<u64>,
    consumed: bool,
    clicked: bool,
    reason: Option<String>,
}

#[derive(Serialize)]
pub struct ScrollbarReplaySample {
    bars: Vec<Bar>,
    scroll_rects: Vec<Scroll>,
    scrollbar_capture: Option<u64>,
    scroll_capture: Option<u64>,
    pointers: Vec<Pointer>,
    cancels: Vec<Pointer>,
    changes: Vec<Change>,
}

#[derive(Serialize)]
struct Bar {
    id: u64,
    axis: String,
    handle: Option<u64>,
    target: Option<u64>,
    track_rect: Option<[f32; 4]>,
    clipped_track_rect: Option<[f32; 4]>,
    handle_rect: Option<[f32; 4]>,
    progress: f32,
    size: f32,
    overflow: f32,
    adjustable: bool,
    issue: Option<String>,
}

#[derive(Serialize)]
struct Scroll {
    id: u64,
    offset: [f32; 2],
    normalized_position: [f32; 2],
    overflow: [f32; 2],
    viewport_size: [f32; 2],
    content_size: [f32; 2],
    fitted: bool,
}

#[derive(Serialize)]
struct Change {
    stable_id: u64,
    axis: String,
    old_progress: f32,
    new_progress: f32,
    source: String,
}

impl ScrollbarReplayTrace {
    /// Record at the same host boundary that delivers the pointer result or drains the cancel queue.
    pub fn record(world: &mut World, event: &CanvasPointerEvent, queued: bool) {
        if !world.contains_resource::<Self>() { return; }
        let id = |entity| scene_record_id(world, entity);
        let sample = Pointer {
            pointer: event.sample.pointer_id,
            action: format!("{:?}", event.sample.action),
            hit: event.hit.and_then(|hit| id(hit.entity)),
            receiver: event.receiver.and_then(|receiver| id(receiver.entity)),
            capture: event.capture.and_then(|receiver| id(receiver.entity)),
            consumed: event.consumed,
            clicked: event.click.is_some(),
            reason: event.cancel_reason.map(|reason| format!("{reason:?}")),
        };
        let mut trace = world.resource_mut::<Self>();
        if queued { trace.cancels.push(sample); } else { trace.pointers.push(sample); }
    }

    pub fn sample(world: &mut World) -> Option<ScrollbarReplaySample> {
        let mut trace = world.get_resource_mut::<Self>()?;
        let Self { pointers, cancels } = std::mem::take(&mut *trace);
        Some(world.resource_scope(|world, mut runtime: bevy_ecs::change_detection::Mut<CanvasRuntime>| {
            let id = |entity| scene_record_id(world, entity);
            let frame = runtime.frame();
            let mut bars = Vec::new();
            let mut scroll_rects = Vec::new();
            for node in &frame.nodes {
                let entity = node.entity;
                let Some(stable_id) = id(entity) else { continue; };
                if let Some(status) = frame.scrollbar_status(entity) {
                    bars.push(Bar {
                        id: stable_id, axis: format!("{:?}", status.axis), handle: status.handle.and_then(id),
                        target: status.target.and_then(|target| id(target.scroll_rect)),
                        track_rect: project_rect(frame, entity, status.track_rect),
                        clipped_track_rect: frame.clipped_screen_rect(entity).map(rect_values),
                        handle_rect: status.handle_rect.and_then(|rect| project_rect(frame, entity, rect)),
                        progress: status.progress, size: status.size, overflow: status.overflow, adjustable: status.adjustable,
                        issue: status.issue.map(|issue| match issue {
                            CanvasScrollbarIssue::TargetBinding(CanvasBindingError::InactiveHierarchy(entity)) => inactive_issue("TargetBinding", id(entity)),
                            CanvasScrollbarIssue::HandleBinding(CanvasBindingError::InactiveHierarchy(entity)) => inactive_issue("HandleBinding", id(entity)),
                            issue => format!("{issue:?}"),
                        }),
                    });
                }
                if let Some(scroll) = runtime.scroll_status(world, entity) {
                    scroll_rects.push(Scroll { id: stable_id, offset: scroll.offset, normalized_position: scroll.normalized_position,
                        overflow: scroll.overflow, viewport_size: scroll.viewport_size, content_size: scroll.content_size, fitted: scroll.fitted });
                }
            }
            bars.sort_by_key(|bar| bar.id);
            scroll_rects.sort_by_key(|scroll| scroll.id);
            let scrollbar_capture = runtime.active_scrollbar_drag(MOUSE_POINTER_ID).and_then(|receiver| id(receiver.entity));
            let scroll_capture = runtime.active_scroll_drag(MOUSE_POINTER_ID).and_then(|receiver| id(receiver.entity));
            let changes = runtime.take_scrollbar_changes().into_iter().map(|change| Change {
                stable_id: change.stable_id, axis: format!("{:?}", change.axis), old_progress: change.old_progress,
                new_progress: change.new_progress, source: format!("{:?}", change.source),
            }).collect();
            ScrollbarReplaySample { bars, scroll_rects, scrollbar_capture, scroll_capture, pointers, cancels, changes }
        }))
    }
}

fn rect_values(rect: UiRect) -> [f32; 4] { [rect.x, rect.y, rect.width, rect.height] }

fn inactive_issue(slot: &str, id: Option<u64>) -> String {
    let id = id.map_or_else(|| "unknown".into(), |id| id.to_string());
    format!("{slot}(InactiveHierarchy({id}))")
}

fn project_rect(frame: &CanvasFrame, owner: Entity, rect: CanvasRect) -> Option<[f32; 4]> {
    let [x0, y0] = frame.project_local(owner, rect.min)?;
    let [x1, y1] = frame.project_local(owner, [rect.min[0], rect.max[1]])?;
    let [x2, y2] = frame.project_local(owner, rect.max)?;
    let [x3, y3] = frame.project_local(owner, [rect.max[0], rect.min[1]])?;
    let left = x0.min(x1).min(x2).min(x3);
    let top = y0.min(y1).min(y2).min(y3);
    Some([left, top, x0.max(x1).max(x2).max(x3) - left, y0.max(y1).max(y2).max(y3) - top])
}

#[derive(Deserialize)]
pub enum ScrollbarReplayEdit {
    ContentHeight(u64, f32),
    FittedHeight(u64, f32),
    Active(u64, bool),
    HorizontalAxis(u64, bool),
    Delete(u64),
}

impl ScrollbarReplayEdit {
    pub fn apply(self, world: &mut World) -> Result<(), String> {
        if !world.contains_resource::<ScrollbarReplayTrace>() { return Err("ScrollbarEdit requires --canvas-screen-reader-evidence".into()); }
        let id = match self {
            Self::ContentHeight(id, _) | Self::FittedHeight(id, _) | Self::Active(id, _) | Self::HorizontalAxis(id, _) | Self::Delete(id) => id,
        };
        let entity = world.query::<Entity>().iter(world).find(|&entity| scene_record_id(world, entity) == Some(id))
            .ok_or_else(|| format!("Scrollbar replay has no scene entity #{id}"))?;
        let missing = |component| format!("Scrollbar replay entity #{id} has no {component}");
        match self {
            Self::ContentHeight(_, height) | Self::FittedHeight(_, height) if !height.is_finite() || height <= 0.0 => {
                return Err("Scrollbar replay height must be finite and positive".into());
            }
            Self::ContentHeight(_, height) => world.get_mut::<RectTransform>(entity).ok_or_else(|| missing("RectTransform"))?.size_delta[1] = height,
            Self::FittedHeight(_, height) => world.get_mut::<UiLayoutElement>(entity).ok_or_else(|| missing("UiLayoutElement"))?.preferred_height = Some(height),
            Self::Active(_, active) => { world.entity_mut(entity).insert(SceneActive(active)); }
            Self::HorizontalAxis(_, enabled) => world.get_mut::<ScrollRect>(entity).ok_or_else(|| missing("ScrollRect"))?.horizontal = enabled,
            Self::Delete(_) => {
                TransactionLog::default().apply(world, TransactionBatch {
                    label: "Scrollbar replay target deletion".into(), ops: vec![SceneOp::Despawn { entity_bits: entity.to_bits() }],
                }).map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }
}
