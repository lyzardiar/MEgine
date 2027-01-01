//! Runtime synchronization and fallback drawing for `UiProgressBar`.

use crate::canvas_dirty::has_component_entities;
use crate::canvas_draw::CanvasDrawCommand;
use bevy_ecs::prelude::*;
use me_base::{ImageFillConfig, ImageFillGeometry, ImageFillMethod, SpriteDrawMode};
use me_scene::{ProgressBarDirection, RectTransform, UiImage, UiProgressBar, UiText};
use me_ui::UiRect;
use me_ui::rect_layout::intersect_rect;

/// Step smooth display values and synchronize bound `fill_rect` / `label_text` entities.
/// Only mutates target components when values actually differ so steady-state dirty checks stay clean.
/// Returns `true` if any progress bar or bound component was updated.
pub fn sync_progress_bars(world: &mut World, dt_secs: f32) -> bool {
    if !has_component_entities::<UiProgressBar>(world) {
        return false;
    }
    let owners: Vec<Entity> = world
        .try_query::<(Entity, &UiProgressBar)>()
        .map(|mut query| {
            query
                .iter(world)
                .filter(|(_, bar)| bar.enabled)
                .map(|(entity, _)| entity)
                .collect()
        })
        .unwrap_or_default();
    if owners.is_empty() {
        return false;
    }
    let mut changed = false;
    for owner in owners {
        let Some(mut snapshot) = world.get::<UiProgressBar>(owner).cloned() else {
            continue;
        };
        let stepped = snapshot.step_display(dt_secs);
        if stepped {
            if let Some(mut bar) = world.get_mut::<UiProgressBar>(owner) {
                bar.display_value = snapshot.display_value;
            }
            changed = true;
        }
        let t = snapshot.normalized_display().clamp(0.0, 1.0);
        let fill_entity = snapshot.fill_rect.resolve(world);
        let label_entity = snapshot.label_text.resolve(world);
        if let Some(fill) = fill_entity {
            if snapshot.direction == ProgressBarDirection::Radial360 {
                if let Some(current) = world.get::<UiImage>(fill) {
                    let needs_update = current.draw_mode != SpriteDrawMode::Filled
                        || current.fill.method != ImageFillMethod::Radial360
                        || (current.fill.amount - t).abs() > 1e-6
                        || current.color != snapshot.fill_color;
                    if needs_update && let Some(mut image) = world.get_mut::<UiImage>(fill) {
                        image.draw_mode = SpriteDrawMode::Filled;
                        image.fill.method = ImageFillMethod::Radial360;
                        image.fill.amount = t;
                        image.color = snapshot.fill_color;
                        changed = true;
                    }
                }
            } else if let Some(current) = world.get::<RectTransform>(fill).copied() {
                let (anchor_min, anchor_max) = anchors_for_direction(snapshot.direction, t);
                let needs_update = current.anchor_min != anchor_min
                    || current.anchor_max != anchor_max
                    || current.size_delta != [0.0, 0.0]
                    || current.anchored_position != [0.0, 0.0];
                if needs_update && let Some(mut rect) = world.get_mut::<RectTransform>(fill) {
                    rect.anchor_min = anchor_min;
                    rect.anchor_max = anchor_max;
                    rect.size_delta = [0.0, 0.0];
                    rect.anchored_position = [0.0, 0.0];
                    changed = true;
                }
            }
        }
        if let Some(label) = label_entity {
            let formatted = snapshot.format_label();
            let needs_update = world
                .get::<UiText>(label)
                .is_some_and(|text| text.text != formatted);
            if needs_update && let Some(mut text) = world.get_mut::<UiText>(label) {
                text.text = formatted;
                changed = true;
            }
        }
    }
    changed
}

#[inline]
fn anchors_for_direction(direction: ProgressBarDirection, t: f32) -> ([f32; 2], [f32; 2]) {
    let t = t.clamp(0.0, 1.0);
    match direction {
        ProgressBarDirection::LeftToRight | ProgressBarDirection::Radial360 => ([0.0, 0.0], [t, 1.0]),
        ProgressBarDirection::RightToLeft => ([1.0 - t, 0.0], [1.0, 1.0]),
        ProgressBarDirection::BottomToTop => ([0.0, 0.0], [1.0, t]),
        ProgressBarDirection::TopToBottom => ([0.0, 1.0 - t], [1.0, 1.0]),
    }
}

/// Draw a built-in background + foreground fill bar when a `UiProgressBar` has no bound `fill_rect`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn append_fallback_commands<'a>(
    world: &World,
    entity: Entity,
    rect: UiRect,
    clip: UiRect,
    alpha: f32,
    projected: bool,
    commands: &mut Vec<CanvasDrawCommand<'a>>,
) {
    let Some(bar) = world.get::<UiProgressBar>(entity).filter(|bar| bar.enabled) else {
        return;
    };
    if bar.fill_rect.resolve(world).is_some() {
        return;
    }
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    if bar.background_color[3] > 0.0 && intersect_rect(rect, clip).is_some() {
        let mut color = bar.background_color;
        color[3] *= alpha;
        commands.push(CanvasDrawCommand::solid(entity, rect, clip, color, projected));
    }
    let t = bar.normalized_display().clamp(0.0, 1.0);
    if t <= 0.0 || bar.fill_color[3] <= 0.0 {
        return;
    }
    let mut color = bar.fill_color;
    color[3] *= alpha;
    if bar.direction == ProgressBarDirection::Radial360 {
        let config = ImageFillConfig {
            method: ImageFillMethod::Radial360,
            origin: 2,
            amount: t,
            clockwise: true,
        };
        let sectors = match config.build_geometry() {
            ImageFillGeometry::Empty => return,
            ImageFillGeometry::Full => None,
            ImageFillGeometry::Radial(pieces) => Some(pieces),
            ImageFillGeometry::Bar(_) => None,
        };
        if intersect_rect(rect, clip).is_some() {
            let mut cmd = CanvasDrawCommand::solid(entity, rect, clip, color, projected);
            cmd.sectors = sectors;
            commands.push(cmd);
        }
        return;
    }
    let fill_rect = match bar.direction {
        ProgressBarDirection::LeftToRight => UiRect { width: rect.width * t, ..rect },
        ProgressBarDirection::RightToLeft => {
            let width = rect.width * t;
            UiRect { x: rect.x + rect.width - width, width, ..rect }
        }
        ProgressBarDirection::BottomToTop => {
            let height = rect.height * t;
            UiRect { y: rect.y + rect.height - height, height, ..rect }
        }
        ProgressBarDirection::TopToBottom => UiRect { height: rect.height * t, ..rect },
        ProgressBarDirection::Radial360 => rect,
    };
    if intersect_rect(fill_rect, clip).is_some() {
        commands.push(CanvasDrawCommand::solid(entity, fill_rect, clip, color, projected));
    }
}
