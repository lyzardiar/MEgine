use super::*;
use me_scene::{DragSourceBinding, DropZoneBinding};

pub(crate) fn source_kind(event: &DragSourceBinding) -> usize {
    match event { SourceEvent::None => 0, SourceEvent::SetText { .. } => 1, SourceEvent::SetEntityActive { .. } => 2, SourceEvent::SetCanvasGroupAlpha { .. } => 3, SourceEvent::ScriptCallback { .. } => 4 }
}

pub(crate) fn zone_kind(event: &DropZoneBinding) -> usize {
    match event { ZoneEvent::None => 0, ZoneEvent::SyncPayloadText { .. } => 1, ZoneEvent::SwapOrCopySprite { .. } => 2, ZoneEvent::ReparentSourceToZone { .. } => 3, ZoneEvent::SetEntityActive { .. } => 4, ZoneEvent::ScriptCallback { .. } => 5 }
}

pub(crate) fn is_field(id: &str) -> bool {
    matches!(id, "CanvasEdit_DragChannel" | "CanvasEdit_DragPayloadTag" | "CanvasEdit_DragPayloadQty" | "CanvasEdit_DragThresholdPx"
        | "CanvasEdit_DragPreviewAlpha" | "CanvasEdit_DragOffsetX" | "CanvasEdit_DragOffsetY" | "CanvasEdit_DragTemplate" | "CanvasEdit_DragFunction"
        | "CanvasEdit_DraggingAlpha" | "CanvasEdit_DragIdleAlpha" | "CanvasEdit_DropTemplate" | "CanvasEdit_DropFunction")
        || channel_index(id).is_some()
}

fn channel_index(id: &str) -> Option<usize> { id.strip_prefix(CHANNEL)?.parse().ok() }
fn number(text: &str) -> Option<f32> { text.trim().parse::<f32>().ok().filter(|v| v.is_finite()) }
fn is_number(id: &str) -> bool { matches!(id, "CanvasEdit_DragThresholdPx" | "CanvasEdit_DragPreviewAlpha" | "CanvasEdit_DragOffsetX" | "CanvasEdit_DragOffsetY" | "CanvasEdit_DraggingAlpha" | "CanvasEdit_DragIdleAlpha") }
pub(crate) fn valid_draft(id: &str, text: &str) -> bool {
    if is_number(id) { number(text).is_some() }
    else if id == "CanvasEdit_DragPayloadQty" { text.trim().parse::<u32>().is_ok() }
    else { true }
}

pub(crate) fn value(world: &World, e: Entity, id: &str) -> Option<String> {
    if let Some(index) = channel_index(id) { return world.get::<UiDropZone>(e)?.accepted_channels.get(index).cloned(); }
    if id.starts_with("CanvasEdit_Drop") {
        return match (&world.get::<UiDropZone>(e)?.on_drop_event, id) {
            (ZoneEvent::SyncPayloadText { template, .. }, "CanvasEdit_DropTemplate") => Some(template.clone()),
            (ZoneEvent::ScriptCallback { fn_name, .. }, "CanvasEdit_DropFunction") => Some(fn_name.clone()),
            _ => None,
        };
    }
    let v = world.get::<UiDragSource>(e)?;
    Some(match id {
        "CanvasEdit_DragChannel" => v.channel.clone(),
        "CanvasEdit_DragPayloadTag" => v.payload_tag.clone(),
        "CanvasEdit_DragPayloadQty" => v.payload_quantity.to_string(),
        "CanvasEdit_DragThresholdPx" => v.drag_threshold_px?.to_string(),
        "CanvasEdit_DragPreviewAlpha" => format!("{:.2}", v.preview_alpha),
        "CanvasEdit_DragOffsetX" => v.preview_offset[0].to_string(),
        "CanvasEdit_DragOffsetY" => v.preview_offset[1].to_string(),
        _ => match (&v.on_drag_event, id) {
            (SourceEvent::SetText { template, .. }, "CanvasEdit_DragTemplate") => template.clone(),
            (SourceEvent::ScriptCallback { fn_name, .. }, "CanvasEdit_DragFunction") => fn_name.clone(),
            (SourceEvent::SetCanvasGroupAlpha { dragging_alpha, .. }, "CanvasEdit_DraggingAlpha") => dragging_alpha.to_string(),
            (SourceEvent::SetCanvasGroupAlpha { idle_alpha, .. }, "CanvasEdit_DragIdleAlpha") => idle_alpha.to_string(),
            _ => return None,
        },
    })
}

pub(crate) fn edit_field(state: &mut EditorState, app: &mut App, e: Entity, id: &str, text: &str) -> bool {
    if !is_field(id) { return false; }
    if !editable(state, e) || value(&app.world, e, id).as_deref().is_none_or(|old| old == text) { return true; }
    if !valid_draft(id, text) {
        state.focused_input = crate::state::FocusedInput::InspectorCanvas;
        state.numeric_field = Some(id.to_owned());
        return true;
    }
    if let Some(index) = channel_index(id) {
        edit_zone(state, app, e, |v| v.accepted_channels[index] = text.into());
    } else if id.starts_with("CanvasEdit_Drop") {
        edit_zone(state, app, e, |v| match (&mut v.on_drop_event, id) {
            (ZoneEvent::SyncPayloadText { template, .. }, "CanvasEdit_DropTemplate") => *template = text.into(),
            (ZoneEvent::ScriptCallback { fn_name, .. }, "CanvasEdit_DropFunction") => *fn_name = text.trim().into(),
            _ => {}
        });
    } else {
        edit_source(state, app, e, |v| match id {
            "CanvasEdit_DragChannel" => v.channel = text.into(),
            "CanvasEdit_DragPayloadTag" => v.payload_tag = text.into(),
            "CanvasEdit_DragPayloadQty" => v.payload_quantity = text.trim().parse().unwrap(),
            "CanvasEdit_DragThresholdPx" => v.drag_threshold_px = number(text),
            "CanvasEdit_DragPreviewAlpha" => v.preview_alpha = number(text).unwrap(),
            "CanvasEdit_DragOffsetX" => v.preview_offset[0] = number(text).unwrap(),
            "CanvasEdit_DragOffsetY" => v.preview_offset[1] = number(text).unwrap(),
            _ => match (&mut v.on_drag_event, id) {
                (SourceEvent::SetText { template, .. }, "CanvasEdit_DragTemplate") => *template = text.into(),
                (SourceEvent::ScriptCallback { fn_name, .. }, "CanvasEdit_DragFunction") => *fn_name = text.trim().into(),
                (SourceEvent::SetCanvasGroupAlpha { dragging_alpha, .. }, "CanvasEdit_DraggingAlpha") => *dragging_alpha = number(text).unwrap(),
                (SourceEvent::SetCanvasGroupAlpha { idle_alpha, .. }, "CanvasEdit_DragIdleAlpha") => *idle_alpha = number(text).unwrap(),
                _ => {}
            }
        });
    }
    true
}
