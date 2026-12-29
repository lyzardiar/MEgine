use me_ecs::{Entity, ParentEntity, SceneActive, World};
use me_scene::{CanvasGroup, DragSourceBindingData as Source, DropZoneBindingData as Zone, RectTransform, UiDragSource, UiDropZone, UiImage, UiText};

use super::{CanvasDragEvent, CanvasDragPhase};

pub(super) fn source_phase(world: &mut World, event: &CanvasDragEvent) {
    let beginning = match event.phase { CanvasDragPhase::BeginDrag => true, CanvasDragPhase::EndDrag | CanvasDragPhase::DragCancel => false, _ => return };
    let Some(binding) = world.get::<UiDragSource>(event.source.entity).map(|component| component.on_drag_event.clone()) else { return; };
    match binding {
        Source::SetText { target, template } => { let target = target.resolve(world); set_text(world, target, &template, event); }
        Source::SetEntityActive { target, active_while_dragging } => { let target = target.resolve(world); set_active(world, target, beginning == active_while_dragging); }
        Source::SetCanvasGroupAlpha { target, dragging_alpha, idle_alpha } => {
            let alpha = if beginning { dragging_alpha } else { idle_alpha };
            if let Some(target) = target.resolve(world) && let Some(mut group) = world.get_mut::<CanvasGroup>(target) {
                group.alpha = me_ui::normalize_group_alpha(alpha);
            }
        }
        _ => {}
    }
}

pub(super) fn dispatch(world: &mut World, event: &CanvasDragEvent) -> bool {
    use me_script::{CanvasDragCancelReason as Cancel, CanvasDragDispatch, CanvasDragOutcome as Outcome};
    use super::{CanvasDragCancel, CanvasDropOutcome};
    if !crate::SCRIPT_CALLBACKS { return true; }
    let target = event.drop_zone.filter(|_| matches!(event.phase, CanvasDragPhase::DropEnter | CanvasDragPhase::DropOver | CanvasDragPhase::DropExit | CanvasDragPhase::Drop))
        .unwrap_or(event.source);
    // Keep balancing the trace when an endpoint was despawned, without invoking a dead slot.
    if world.get_entity(target.entity).is_err() { return true; }
    if event.phase == CanvasDragPhase::DragCancel && world.get::<UiDragSource>(target.entity).is_none_or(|source| !source.enabled) { return true; }
    let route = if target == event.source && !matches!(event.phase, CanvasDragPhase::DropEnter | CanvasDragPhase::DropOver | CanvasDragPhase::DropExit | CanvasDragPhase::Drop) {
        match world.get::<UiDragSource>(target.entity).map(|source| &source.on_drag_event) {
            Some(Source::ScriptCallback { target, fn_name }) => Some((*target, fn_name.clone())),
            _ => None,
        }
    } else {
        match world.get::<UiDropZone>(target.entity).map(|zone| &zone.on_drop_event) {
            Some(Zone::ScriptCallback { target, fn_name }) => Some((*target, fn_name.clone())),
            _ => None,
        }
    };
    let route = route.as_ref().and_then(|(binding, name)| {
        (!name.trim().is_empty()).then(|| (binding.resolve(world).unwrap_or(target.canvas), name.as_str()))
    });
    let outcome = match event.outcome {
        None => Outcome::Pending,
        Some(CanvasDropOutcome::Committed) => Outcome::Committed,
        Some(CanvasDropOutcome::RejectedNoTarget) => Outcome::RejectedNoTarget,
        Some(CanvasDropOutcome::RejectedDisabledTarget) => Outcome::RejectedDisabledTarget,
        Some(CanvasDropOutcome::RejectedChannelMismatch) => Outcome::RejectedChannelMismatch,
        Some(CanvasDropOutcome::RejectedSelfDrop) => Outcome::RejectedSelfDrop,
        Some(CanvasDropOutcome::RejectedByScript) => Outcome::RejectedByScript,
        Some(CanvasDropOutcome::Cancelled) => Outcome::Cancelled,
    };
    let cancel_reason = event.cancel_reason.map(|reason| match reason {
        CanvasDragCancel::ReceiverInvalid => Cancel::ReceiverInvalid,
        CanvasDragCancel::CanvasInvalid => Cancel::CanvasInvalid,
        CanvasDragCancel::Escape => Cancel::Escape,
        CanvasDragCancel::RightClick => Cancel::RightClick,
        CanvasDragCancel::FocusLost => Cancel::FocusLost,
        CanvasDragCancel::Host => Cancel::Host,
        CanvasDragCancel::ViewChanged => Cancel::ViewChanged,
        CanvasDragCancel::ViewUnavailable => Cancel::ViewUnavailable,
    });
    let script_event = me_script::CanvasDragEvent {
        pointer_id: event.pointer_id, phase: event.phase, source_entity: event.source.entity,
        drop_zone_entity: event.drop_zone.map(|zone| zone.entity), channel: &event.channel, payload_tag: &event.payload_tag,
        payload_quantity: event.payload_quantity, window_pos: event.window_pos, source_local_pos: event.source_local_pos,
        drop_local_pos: event.drop_local_pos, drop_count: event.drop_count, outcome, cancel_reason,
    };
    me_script::dispatch_canvas_drag_event(world, target.entity, route, &script_event) != CanvasDragDispatch::RejectedByScript
}

pub(super) fn commit(world: &mut World, event: &CanvasDragEvent) {
    let Some(zone) = event.drop_zone else { return; };
    let Some(component) = world.get::<UiDropZone>(zone.entity) else { return; };
    let graphic = graphic_target(world, zone.entity, component);
    let owner = event.source.entity;
    match component.on_drop_event.clone() {
        Zone::SyncPayloadText { target, template } => { let target = target.resolve(world); set_text(world, target, &template, event); }
        Zone::SetEntityActive { target, active_on_drop } => { let target = target.resolve(world); set_active(world, target, active_on_drop); }
        Zone::SwapOrCopySprite { swap_with_source } => {
            let Some(target) = graphic.filter(|&target| target != owner) else { return; };
            let Some(source) = world.get::<UiImage>(owner).map(sprite) else { return; };
            let Some(previous) = world.get::<UiImage>(target).map(sprite) else { return; };
            replace_sprite(world, target, source);
            if swap_with_source { replace_sprite(world, owner, previous); }
        }
        Zone::ReparentSourceToZone { target_parent, reset_anchored_position } => {
            let target = target_parent.resolve(world).unwrap_or(zone.entity);
            let mut cursor = Some(target);
            for _ in 0..=world.entities().len() {
                let Some(entity) = cursor else {
                    if let Ok(mut source) = world.get_entity_mut(owner) { source.insert(ParentEntity(target)); }
                    if reset_anchored_position && let Some(mut rect) = world.get_mut::<RectTransform>(owner) { rect.anchored_position = [0.0; 2]; }
                    break;
                };
                if entity == owner { break; }
                cursor = world.get::<ParentEntity>(entity).map(|parent| parent.0);
            }
        }
        _ => {}
    }
}

pub(crate) fn graphic_target(world: &World, owner: Entity, zone: &UiDropZone) -> Option<Entity> {
    zone.target_graphic.resolve(world).filter(|&entity| world.get::<UiImage>(entity).is_some())
        .or_else(|| world.get::<UiImage>(owner).map(|_| owner))
}

fn sprite(image: &UiImage) -> (Option<me_base::AssetGuid>, String, u32) {
    (image.sprite_guid, image.sprite_path.clone(), image.sprite_slice_id)
}

fn replace_sprite(world: &mut World, entity: Entity, (guid, path, slice): (Option<me_base::AssetGuid>, String, u32)) {
    if let Some(mut image) = world.get_mut::<UiImage>(entity) { (image.sprite_guid, image.sprite_path, image.sprite_slice_id) = (guid, path, slice); }
}

fn set_text(world: &mut World, target: Option<Entity>, template: &str, event: &CanvasDragEvent) {
    let Some(mut text) = target.and_then(|entity| world.get_mut::<UiText>(entity)) else { return; };
    let mut rendered = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((prefix, next)) = rest.split_once('{') {
        rendered.push_str(prefix);
        let Some((key, remainder)) = next.split_once('}') else { rest = &rest[prefix.len()..]; break; };
        match key {
            "phase" => rendered.push_str(event.phase.as_str()),
            "channel" => rendered.push_str(&event.channel),
            "tag" => rendered.push_str(&event.payload_tag),
            "qty" => rendered.push_str(&event.payload_quantity.to_string()),
            "dropCount" => rendered.push_str(&event.drop_count.to_string()),
            "outcome" => rendered.push_str(&event.outcome.map_or(String::new(), |outcome| format!("{outcome:?}"))),
            "cancelReason" => rendered.push_str(&event.cancel_reason.map_or(String::new(), |reason| format!("{reason:?}"))),
            _ => { rendered.push('{'); rendered.push_str(key); rendered.push('}'); }
        }
        rest = remainder;
    }
    rendered.push_str(rest);
    if text.text != rendered { text.text = rendered; }
}

fn set_active(world: &mut World, target: Option<Entity>, value: bool) {
    if let Some(target) = target && let Ok(mut entity) = world.get_entity_mut(target) { entity.insert(SceneActive(value)); }
}
