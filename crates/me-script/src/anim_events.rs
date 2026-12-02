//! Shared event arguments and ordered slot receipts for animation clip events.

use crate::{ScriptFault, callback::{Hook, SlotArgs}, session::with_host};
use me_ecs::{Entity, World};
#[cfg(not(target_arch = "wasm32"))]
use crate::host_api::entity_object;
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Ctx, Function, IntoJs, Object, Value, object::Property};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ScriptAnimationEventParam {
    #[default]
    None,
    Int(i32),
    Float(f32),
    Bool(bool),
    String(String),
}

#[derive(Clone, Copy, Debug)]
pub struct ScriptAnimationEventContext<'a> {
    pub player: Entity,
    pub clip_name: &'a str,
    pub state_name: Option<&'a str>,
    pub tick: u32,
    pub slot: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScriptAnimationEventOutcome {
    /// At least one slot committed or rolled back an attempted delivery.
    Dispatched,
    #[default]
    NoEnabledScript,
    SkippedFaultedSlots,
    MissingEventHandler,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScriptAnimationEventSlotOutcome {
    SkippedUnassigned,
    SkippedDisabled,
    SkippedFaulted,
    SkippedInactive,
    MissingHandler,
    Committed { ops: usize },
    RolledBack { ops: usize, fault: ScriptFault },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptAnimationEventSlotResult {
    pub slot_index: usize,
    pub slot_id: u32,
    /// The generation resolved for this dispatch, when the slot is tracked in Play.
    pub generation: Option<u64>,
    pub outcome: ScriptAnimationEventSlotOutcome,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ScriptAnimationEventDispatch {
    pub outcome: ScriptAnimationEventOutcome,
    pub slots: Vec<ScriptAnimationEventSlotResult>,
}

impl ScriptAnimationEventDispatch {
    pub(crate) fn from_slots(slots: Vec<ScriptAnimationEventSlotResult>) -> Self {
        use ScriptAnimationEventSlotOutcome as Slot;
        let outcome = if slots.iter().any(|slot| matches!(slot.outcome, Slot::Committed { .. } | Slot::RolledBack { .. })) {
            ScriptAnimationEventOutcome::Dispatched
        } else if slots.iter().any(|slot| slot.outcome == Slot::MissingHandler) {
            ScriptAnimationEventOutcome::MissingEventHandler
        } else if slots.iter().any(|slot| slot.outcome == Slot::SkippedFaulted) {
            ScriptAnimationEventOutcome::SkippedFaultedSlots
        } else {
            ScriptAnimationEventOutcome::NoEnabledScript
        };
        Self { outcome, slots }
    }
}

pub fn is_reserved_animation_event_function(name: &str) -> bool {
    name == "fields" || Hook::ALL.iter().any(|hook| hook.name() == name)
}

/// Dispatch one event to a resolved, active target. The caller owns binding resolution
/// and event-level warning deduplication. Slot faults are diagnosed by the script session.
pub fn call_animation_event(world: &mut World, target: Entity, function: &str, param: &ScriptAnimationEventParam, event_ctx: ScriptAnimationEventContext<'_>) -> ScriptAnimationEventDispatch {
    if is_reserved_animation_event_function(function) {
        return ScriptAnimationEventDispatch { outcome: ScriptAnimationEventOutcome::MissingEventHandler, slots: Vec::new() };
    }
    let args = SlotArgs::Animation { function, param, context: event_ctx };
    with_host(world, |host, world| {
        host.session.as_mut().map_or_else(ScriptAnimationEventDispatch::default, |session| {
            session.animation_callback(world, &mut host.vm, &mut host.diagnostics, target, args)
        })
    }).unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptAnimationEventParam {
    pub(crate) fn to_js<'js>(&self, ctx: &Ctx<'js>) -> rquickjs::Result<Value<'js>> {
        match self {
            Self::None => Ok(Value::new_undefined(ctx.clone())),
            Self::Int(value) => value.into_js(ctx),
            Self::Float(value) => value.into_js(ctx),
            Self::Bool(value) => value.into_js(ctx),
            Self::String(value) => value.as_str().into_js(ctx),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl ScriptAnimationEventContext<'_> {
    pub(crate) fn to_js<'js>(self, ctx: &Ctx<'js>, freeze: &Function<'js>) -> rquickjs::Result<Object<'js>> {
        let object = Object::new(ctx.clone())?;
        let player: Object = freeze.call((entity_object(ctx, self.player)?,))?;
        let state = match self.state_name {
            Some(name) => name.into_js(ctx)?,
            None => Value::new_null(ctx.clone()),
        };
        object.prop("clipName", Property::from(self.clip_name).enumerable())?;
        object.prop("stateName", Property::from(state).enumerable())?;
        object.prop("tick", Property::from(f64::from(self.tick)).enumerable())?;
        object.prop("slot", Property::from(f64::from(self.slot)).enumerable())?;
        object.prop("playerEntityId", Property::from(player).enumerable())?;
        freeze.call((object,))
    }
}
