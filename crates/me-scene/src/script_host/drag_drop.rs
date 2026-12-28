//! Scene-backed drag/drop reads and staged writes available to script sessions.

use std::collections::HashMap;
use bevy_ecs::prelude::Resource;
use me_ecs::{Entity, World};
use me_script::{ScriptCanvasDragWrite, ScriptDragSourceState, ScriptDropZoneState};
use me_base::drag_drop::{normalize_accepted_channels, normalize_channel, normalize_payload_tag};

use crate::{UiDragSource, UiDropZone};

/// Per-play count publication for script queries. Scene archives only serialize authored components.
#[derive(Default, Resource)]
pub(super) struct CanvasDropRuntimeCounts(pub HashMap<Entity, u32>);

pub(super) fn source(world: &World, entity: Entity) -> Option<ScriptDragSourceState> {
    let source = world.get::<UiDragSource>(entity)?;
    Some(ScriptDragSourceState { enabled: source.enabled, interactable: source.interactable, channel: source.channel.clone(),
        payload_tag: source.payload_tag.clone(), payload_quantity: source.payload_quantity })
}

pub(super) fn zone(world: &World, entity: Entity) -> Option<ScriptDropZoneState> {
    let zone = world.get::<UiDropZone>(entity)?;
    let drop_count = world.get_resource::<CanvasDropRuntimeCounts>().and_then(|counts| counts.0.get(&entity)).copied().unwrap_or_default();
    Some(ScriptDropZoneState { enabled: zone.enabled, interactable: zone.interactable, accepted_channels: zone.accepted_channels.clone(),
        allow_self_drop: zone.allow_self_drop, drop_count })
}

pub(super) fn write(world: &mut World, entity: Entity, write: ScriptCanvasDragWrite) -> bool {
    match write {
        ScriptCanvasDragWrite::SourceInteractable(value) => {
            let Some(mut source) = world.get_mut::<UiDragSource>(entity) else { return false; };
            if source.interactable == value { return false; }
            source.interactable = value;
        }
        ScriptCanvasDragWrite::Channel(value) => {
            let Some(mut source) = world.get_mut::<UiDragSource>(entity) else { return false; };
            let value = normalize_channel(&value);
            if source.channel == value { return false; }
            source.channel = value.into();
        }
        ScriptCanvasDragWrite::Payload { mut tag, quantity } => {
            let Some(mut source) = world.get_mut::<UiDragSource>(entity) else { return false; };
            normalize_payload_tag(&mut tag);
            if source.payload_tag == tag && source.payload_quantity == quantity { return false; }
            (source.payload_tag, source.payload_quantity) = (tag, quantity);
        }
        ScriptCanvasDragWrite::ZoneInteractable(value) => {
            let Some(mut zone) = world.get_mut::<UiDropZone>(entity) else { return false; };
            if zone.interactable == value { return false; }
            zone.interactable = value;
        }
        ScriptCanvasDragWrite::ZoneChannels(mut value) => {
            let Some(mut zone) = world.get_mut::<UiDropZone>(entity) else { return false; };
            normalize_accepted_channels(&mut value);
            if zone.accepted_channels == value { return false; }
            zone.accepted_channels = value;
        }
    }
    true
}
