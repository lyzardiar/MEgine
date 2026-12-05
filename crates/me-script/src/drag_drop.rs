use crate::{callback::Hook, session::with_host};
use me_ecs::{Entity, World};

macro_rules! event_enum {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => stringify!($variant)),+ }
            }
        }
    };
}

event_enum!(CanvasDragPhase { BeginDrag, Drag, EndDrag, DragCancel, DropEnter, DropOver, DropExit, Drop });
event_enum!(CanvasDragOutcome { Pending, Committed, RejectedNoTarget, RejectedDisabledTarget, RejectedChannelMismatch, RejectedSelfDrop, RejectedByScript, Cancelled });
event_enum!(CanvasDragCancelReason { ReceiverInvalid, CanvasInvalid, Escape, RightClick, FocusLost, Host, ViewChanged, ViewUnavailable });

impl CanvasDragPhase {
    pub(crate) fn hook(self) -> Hook {
        match self {
            Self::BeginDrag => Hook::BeginDrag, Self::Drag => Hook::Drag, Self::EndDrag => Hook::EndDrag, Self::DragCancel => Hook::DragCancel,
            Self::DropEnter => Hook::DropEnter, Self::DropOver => Hook::DropOver, Self::DropExit => Hook::DropExit, Self::Drop => Hook::Drop,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CanvasDragEvent<'a> {
    pub pointer_id: u64,
    pub phase: CanvasDragPhase,
    pub source_entity: Entity,
    pub drop_zone_entity: Option<Entity>,
    pub channel: &'a str,
    pub payload_tag: &'a str,
    pub payload_quantity: u32,
    pub window_pos: [f32; 2],
    pub source_local_pos: [f32; 2],
    pub drop_local_pos: Option<[f32; 2]>,
    pub drop_count: u32,
    pub outcome: CanvasDragOutcome,
    pub cancel_reason: Option<CanvasDragCancelReason>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasDragDispatch {
    #[default]
    Accepted,
    RejectedByScript,
}

/// Runs the optional declarative route first. Drop writes are committed only if
/// the route and all healthy component callbacks accept the drop.
pub fn dispatch_canvas_drag_event(world: &mut World, entity: Entity, route: Option<(Entity, &str)>, event: &CanvasDragEvent<'_>) -> CanvasDragDispatch {
    with_host(world, |host, world| {
        host.session.as_mut().map(|session| session.drag_callback(world, &mut host.vm, &mut host.diagnostics, entity, route, event))
    }).flatten().unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptDragSourceState {
    pub enabled: bool,
    pub interactable: bool,
    pub channel: String,
    pub payload_tag: String,
    pub payload_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptDropZoneState {
    pub enabled: bool,
    pub interactable: bool,
    pub accepted_channels: Vec<String>,
    pub allow_self_drop: bool,
    pub drop_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptCanvasDragWrite {
    SourceInteractable(bool),
    Channel(String),
    Payload { tag: String, quantity: u32 },
    ZoneInteractable(bool),
    ZoneChannels(Vec<String>),
}

pub(crate) fn is_write(op: &str) -> bool {
    matches!(op, "setDragSourceInteractable" | "setDragChannel" | "setDragPayload" | "setDropZoneInteractable" | "setDropZoneChannels")
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod js {
    use super::*;
    use crate::host_api::{array, entity_object};
    use rquickjs::{Ctx, Function, Object, Value};

    pub fn event<'js>(ctx: &Ctx<'js>, freeze: &Function<'js>, ev: &CanvasDragEvent<'_>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        let null = || Value::new_null(ctx.clone());
        object.set("pointerId", ev.pointer_id as f64)?;
        object.set("phase", ev.phase.as_str())?;
        object.set("sourceEntity", freeze.call::<_, Object>((entity_object(ctx, ev.source_entity)?,))?)?;
        let zone = match ev.drop_zone_entity {
            Some(zone) => freeze.call((entity_object(ctx, zone)?,))?,
            None => null(),
        };
        object.set("dropZoneEntity", zone)?;
        object.set("channel", ev.channel)?;
        object.set("payloadTag", ev.payload_tag)?;
        object.set("payloadQuantity", ev.payload_quantity)?;
        object.set("windowPos", freeze.call::<_, Value>((array(ctx, ev.window_pos)?,))?)?;
        object.set("sourceLocalPos", freeze.call::<_, Value>((array(ctx, ev.source_local_pos)?,))?)?;
        let drop_pos = match ev.drop_local_pos {
            Some(pos) => freeze.call((array(ctx, pos)?,))?,
            None => null(),
        };
        object.set("dropLocalPos", drop_pos)?;
        object.set("dropCount", ev.drop_count)?;
        object.set("outcome", ev.outcome.as_str())?;
        match ev.cancel_reason {
            Some(reason) => object.set("cancelReason", reason.as_str())?,
            None => object.set("cancelReason", null())?,
        }
        freeze.call((object,))
    }
}
