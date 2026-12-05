use super::{Snapshot, StagedOp};
use crate::{ScriptCanvasDragWrite, host_api::staging::EntitySnapshot, physics_3d::unsigned_mask};
use me_ecs::Entity;
use rquickjs::{Array, Ctx, Exception, FromJs, Object, Value};

pub(super) fn read<'js>(ctx: &Ctx<'js>, op: &str, state: Option<&EntitySnapshot>) -> rquickjs::Result<Value<'js>> {
    let object = Object::new(ctx.clone())?;
    if op == "getDragSource" {
        let Some(source) = state.and_then(|state| state.drag_source.as_ref()) else { return Ok(Value::new_null(ctx.clone())); };
        object.set("enabled", source.enabled)?;
        object.set("interactable", source.interactable)?;
        object.set("channel", source.channel.as_str())?;
        object.set("payloadTag", source.payload_tag.as_str())?;
        object.set("payloadQuantity", source.payload_quantity)?;
    } else {
        let Some(zone) = state.and_then(|state| state.drop_zone.as_ref()) else { return Ok(Value::new_null(ctx.clone())); };
        object.set("enabled", zone.enabled)?;
        object.set("interactable", zone.interactable)?;
        let channels = Array::new(ctx.clone())?;
        for (index, name) in zone.accepted_channels.iter().enumerate() { channels.set(index, name.as_str())?; }
        object.set("acceptedChannels", channels)?;
        object.set("allowSelfDrop", zone.allow_self_drop)?;
        object.set("dropCount", zone.drop_count)?;
    }
    Ok(object.into_value())
}

pub(super) fn write<'js>(ctx: &Ctx<'js>, op: &str, target: Option<Entity>, value: Value<'js>, quantity: Option<Value<'js>>, snapshot: &Snapshot) -> rquickjs::Result<Option<StagedOp>> {
    use ScriptCanvasDragWrite::*;
    let boolean = || value.as_bool().ok_or_else(|| Exception::throw_type(ctx, "expected a boolean"));
    let (command, source) = match op {
        "setDragSourceInteractable" => (SourceInteractable(boolean()?), true),
        "setDragChannel" => (Channel(String::from_js(ctx, value)?), true),
        "setDragPayload" => {
            let quantity = quantity.ok_or_else(|| Exception::throw_type(ctx, "expected a payload quantity"))?;
            (Payload { tag: String::from_js(ctx, value)?, quantity: unsigned_mask(ctx, quantity)? }, true)
        }
        "setDropZoneInteractable" => (ZoneInteractable(boolean()?), false),
        "setDropZoneChannels" => {
            let channels = Array::from_js(ctx, value)?;
            (ZoneChannels(channels.iter::<String>().collect::<rquickjs::Result<_>>()?), false)
        }
        _ => unreachable!("validated Canvas drag operation"),
    };
    Ok(target.filter(|entity| snapshot.entities.get(entity).is_some_and(|entry| {
        if source { entry.drag_source.is_some() } else { entry.drop_zone.is_some() }
    })).map(|entity| StagedOp::CanvasDrag(entity, command)))
}
