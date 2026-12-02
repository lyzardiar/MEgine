//! Adapter for the effective ScrollRect values published by a Canvas frame.

use me_ecs::{Entity, World};
use me_scene::{ScrollbarAxis, ScrollbarScrollTarget};
use me_ui_bridge::{CanvasRuntime, CanvasScrollStatus};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EffectiveReadings { pub progress: f32, pub size: f32, pub overflow: f32 }

pub(super) fn effective(world: &World, owner: Entity, axis: ScrollbarAxis, target: ScrollbarScrollTarget) -> Option<EffectiveReadings> {
    let runtime = world.get_resource::<CanvasRuntime>()?;
    let frame = runtime.frame();
    let bar = frame.node(owner)?;
    frame.clipped_screen_rect(owner)?;
    let scroll = runtime.scroll_status(world, target.scroll_rect)?;
    if scroll.receiver.canvas != bar.canvas || (scroll.viewport, scroll.content) != (target.viewport, target.content) { return None; }
    from_scroll_status(axis, scroll)
}

pub(super) fn from_scroll_status(axis: ScrollbarAxis, scroll: CanvasScrollStatus) -> Option<EffectiveReadings> {
    let i = usize::from(axis == ScrollbarAxis::Vertical);
    let (position, view, content, overflow) = (scroll.normalized_position[i], scroll.viewport_size[i], scroll.content_size[i], scroll.overflow[i]);
    if ![position, view, content, overflow].into_iter().all(f32::is_finite) || view <= 0.0 || content < 0.0 || overflow < 0.0 { return None; }
    if overflow == 0.0 { return Some(EffectiveReadings { progress: 0.0, size: 1.0, overflow }); }
    let progress = if i == 0 { position } else { 1.0 - position };
    let size = if content == 0.0 { 1.0 } else { (view / content).min(1.0) };
    Some(EffectiveReadings { progress: progress.clamp(0.0, 1.0), size, overflow })
}
