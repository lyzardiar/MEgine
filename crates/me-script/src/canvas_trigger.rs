//! Dispatch one authored Canvas EventTrigger row into a live script slot.

use crate::{ScriptFault, session::with_host};
use me_ecs::{Entity, World};

/// Shared with the scene component through its `me-script` dependency.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum CanvasTriggerKind {
    PointerEnter,
    PointerExit,
    PointerClick,
    FocusGained,
    FocusLost,
}

impl CanvasTriggerKind {
    pub const ALL: [Self; 5] = [Self::PointerEnter, Self::PointerExit, Self::PointerClick, Self::FocusGained, Self::FocusLost];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PointerEnter => "PointerEnter",
            Self::PointerExit => "PointerExit",
            Self::PointerClick => "PointerClick",
            Self::FocusGained => "FocusGained",
            Self::FocusLost => "FocusLost",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTriggerEvent {
    pub kind: CanvasTriggerKind,
    pub source: Entity,
    pub canvas: Entity,
    pub pointer_id: Option<u64>,
    pub target_px: Option<[f32; 2]>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CanvasTriggerSkipReason {
    SessionInactive,
    TargetMissing,
    TargetInactive,
    SlotMissing,
    SlotDisabled,
    SlotUnassigned,
    SlotFaulted,
    SlotInactive,
    MethodMissing,
    PreparationFailed(ScriptFault),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CanvasTriggerDispatch {
    Skipped(CanvasTriggerSkipReason),
    Succeeded,
    Failed(ScriptFault),
    Interrupted,
}

impl CanvasTriggerDispatch {
    pub fn attempted(&self) -> bool { !matches!(self, Self::Skipped(_)) }
}

/// Invokes `method(ctx, event)` with the selected slot instance as `this`.
/// Source eligibility and deduplication of skipped-row diagnostics belong to the Canvas router.
pub fn dispatch_canvas_trigger(world: &mut World, target: Entity, slot_id: u32, method: &str, event: &CanvasTriggerEvent) -> CanvasTriggerDispatch {
    let event = if matches!(event.kind, CanvasTriggerKind::FocusGained | CanvasTriggerKind::FocusLost) {
        CanvasTriggerEvent { pointer_id: None, target_px: None, ..*event }
    } else { *event };
    with_host(world, |host, world| {
        let Some(session) = host.session.as_mut() else { return CanvasTriggerDispatch::Skipped(CanvasTriggerSkipReason::SessionInactive); };
        session.canvas_trigger(world, &mut host.vm, &mut host.diagnostics, (target, slot_id), method, &event)
    }).unwrap_or(CanvasTriggerDispatch::Skipped(CanvasTriggerSkipReason::SessionInactive))
}

#[cfg(not(target_arch = "wasm32"))]
impl CanvasTriggerEvent {
    pub(crate) fn to_js<'js>(&self, ctx: &rquickjs::Ctx<'js>, freeze: &rquickjs::Function<'js>) -> rquickjs::Result<rquickjs::Object<'js>> {
        use crate::host_api::{array, entity_object};
        use rquickjs::{Object, Value};
        let event = Object::new(ctx.clone())?;
        let null = || Value::new_null(ctx.clone());
        event.set("kind", self.kind.as_str())?;
        event.set("source", freeze.call::<_, Object>((entity_object(ctx, self.source)?,))?)?;
        event.set("canvas", freeze.call::<_, Object>((entity_object(ctx, self.canvas)?,))?)?;
        match self.pointer_id {
            Some(id) => event.set("pointerId", id as f64)?,
            None => event.set("pointerId", null())?,
        }
        let px = match self.target_px {
            Some(px) => freeze.call((array(ctx, px)?,))?,
            None => null(),
        };
        event.set("targetPx", px)?;
        freeze.call((event,))
    }
}
