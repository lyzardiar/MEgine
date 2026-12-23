use super::*;
use crate::canvas_ops::standard_controls::StandardControlPart as Part;
use me_scene::transaction::{CanvasSpawn, CanvasSpawnParent as Parent};
use me_scene::{RectTransform, SceneName};

const VALUE_FIELD: &str = "Input_SliderValue";
const RAIL: &str = "Slider_SliderValue";

pub(crate) fn drag_initial(world: &World, e: Entity, id: &str) -> Option<(&'static str, f32, Option<f32>)> {
    let slider = world.get::<UiSlider>(e)?;
    let values = slider.effective_values();
    if values.effective_max <= values.effective_min { return None; }
    match id {
        RAIL => Some((VALUE_FIELD, values.effective_value, None)),
        VALUE_FIELD => {
            let step = if slider.whole_numbers { 1.0 } else { values.effective_step * 0.1 };
            Some((VALUE_FIELD, values.effective_value, Some(step.max(f32::MIN_POSITIVE))))
        }
        _ => None,
    }
}

pub(crate) fn drag_value(world: &World, e: Entity, fraction: f32) -> Option<f32> {
    Some(value_at(world.get::<UiSlider>(e)?, fraction))
}

pub(crate) fn value_at(slider: &UiSlider, fraction: f32) -> f32 {
    let values = slider.effective_values();
    let min = f64::from(values.effective_min);
    let max = f64::from(values.effective_max);
    (min + (max - min) * f64::from(fraction.clamp(0.0, 1.0))) as f32
}

pub(super) fn value_ops(world: &World, e: Entity, mut value: UiSlider) -> Vec<SceneOp> {
    value.normalize_values();
    if world.get::<UiSlider>(e) == Some(&value) { Vec::new() } else { vec![edit_op(e, Edit::Slider(Some(value)))] }
}

pub(super) fn vertical(dir: SliderDirection) -> bool {
    matches!(dir, SliderDirection::BottomToTop | SliderDirection::TopToBottom)
}

pub(super) fn template(part: Part, parent: Parent, sibling: u32, vertical: bool) -> CanvasSpawn {
    let mut record = part.record(parent, sibling);
    if vertical && let Some(Edit::Rect(Some(rect))) = record.components.first_mut() { *rect = transpose(*rect); }
    record
}

pub(super) fn child(world: &World, parent: Entity, name: &str) -> Option<Entity> {
    world.archetypes().iter().flat_map(|a| a.entities()).map(|entry| entry.id()).filter(|&e| {
        world.get::<ParentEntity>(e).is_some_and(|p| p.0 == parent)
            && world.get::<SceneName>(e).is_some_and(|n| n.0 == name)
    }).min_by_key(|&e| order_key(world, e))
}

fn transpose(mut rect: RectTransform) -> RectTransform {
    for axes in [&mut rect.anchor_min, &mut rect.anchor_max, &mut rect.pivot, &mut rect.size_delta, &mut rect.anchored_position] { axes.swap(0, 1); }
    rect
}

fn standard_rect(world: &World, entity: Entity, part: Part, vertical: bool) -> Option<RectTransform> {
    let record = template(part, Parent::Earlier(0), 0, vertical);
    let Edit::Rect(Some(rect)) = record.components.first()? else { return None };
    (world.get::<RectTransform>(entity) == Some(rect)).then_some(*rect)
}

pub(super) fn direction_ops(world: &World, owner: Entity, value: UiSlider) -> Vec<SceneOp> {
    let Some(current) = world.get::<UiSlider>(owner) else { return Vec::new(); };
    let was_vertical = vertical(current.direction);
    let mut ops = Vec::new();
    if was_vertical != vertical(value.direction)
        && let (Ok(fill), Ok(handle)) = (Slot::SliderFill.resolve(world, owner), Slot::SliderHandle.resolve(world, owner))
        && let (Some(fill_area), Some(handle_area), Some(background)) =
            (child(world, owner, "Fill Area"), child(world, owner, "Handle Slide Area"), child(world, owner, "Background"))
        && child(world, fill_area, "Fill") == Some(fill) && child(world, handle_area, "Handle") == Some(handle) {
        let parts = [(background, Part::SliderBackground), (fill_area, Part::SliderFillArea), (fill, Part::SliderFill),
            (handle_area, Part::SliderHandleArea), (handle, Part::SliderHandle)];
        let standard_parts: Option<Vec<_>> = parts.into_iter().map(|(e, part)| standard_rect(world, e, part, was_vertical).map(|rect| (e, rect))).collect();
        if let Some(parts) = standard_parts {
            for (entity, rect) in parts { ops.push(edit_op(entity, Edit::Rect(Some(transpose(rect))))); }
            if let Some(rect) = world.get::<RectTransform>(owner).copied() {
                let default_size = if was_vertical { [28.0, 200.0] } else { [200.0, 28.0] };
                if rect.size_delta == default_size {
                    ops.push(edit_op(owner, Edit::Rect(Some(RectTransform { size_delta: [default_size[1], default_size[0]], ..rect }))));
                }
            }
        }
    }
    ops.extend(value_ops(world, owner, value));
    ops
}
