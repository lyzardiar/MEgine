//! Event footer presentation for the shared Inspector receiver diagnostics.
use super::*;
use crate::{inspector_anim2d::events as receivers, menu_engine::{MenuEntry, item}};
use me_anim::anim2d::AnimationEventMarker2D;
use receivers::ReceiverKind;

const BIND: &str = "Btn_Tl2dEventBindSlot";
const REBIND: &str = "Btn_Tl2dEventRebindSlot";
const TARGET: &str = "Btn_Tl2dSelectSlotTarget";
const INSPECT: &str = "Btn_Tl2dInspectTargetScripts";
const STUB: &str = "Btn_Tl2dCopyHandlerStub";
const FAULT: &str = "Btn_Tl2dInspectEventFault";

pub(crate) struct ReceiverStatus {
    pub message: String,
    pub error: bool,
    pub action: Option<(&'static str, &'static str)>,
}

pub(crate) fn status(state: &EditorState, app: &App, event: &AnimationEventMarker2D) -> Option<ReceiverStatus> {
    describe(app, event, receivers::receiver_status(state, app, state.anim2d.owner?, event))
}

pub(crate) fn statuses(state: &EditorState, app: &App, events: &[AnimationEventMarker2D]) -> Vec<Option<ReceiverStatus>> {
    let Some(owner) = state.anim2d.owner else { return events.iter().map(|_| None).collect(); };
    events.iter().zip(receivers::receiver_statuses(state, app, owner, events)).map(|(event, result)| describe(app, event, result)).collect()
}

fn describe(app: &App, event: &AnimationEventMarker2D, result: receivers::ReceiverStatus) -> Option<ReceiverStatus> {
    let action = match result.kind {
        ReceiverKind::Ready => return None,
        ReceiverKind::BindingMissing => (BIND, "Pick Entity…"),
        ReceiverKind::TargetMissing(_) => (REBIND, "Rebind…"),
        ReceiverKind::PlayerInactive | ReceiverKind::TargetInactive => (TARGET, "Select in Hierarchy"),
        ReceiverKind::NoEnabledScript => (INSPECT, "Inspect Target Scripts"),
        ReceiverKind::MissingEventHandler => (STUB, "Copy Method Stub"),
        ReceiverKind::Faulted => (FAULT, "Inspect Fault"),
    };
    Some(ReceiverStatus { message: result.summary(app, event), error: matches!(result.kind, ReceiverKind::TargetMissing(_) | ReceiverKind::Faulted), action: Some(action) })
}

pub(crate) fn method_entries(state: &EditorState, app: &App, event: &AnimationEventMarker2D) -> Vec<MenuEntry> {
    state.anim2d.owner.into_iter().flat_map(|owner| receivers::method_candidates(state, app, owner, event.slot)).map(|candidate| {
        let order = candidate.script_slots.iter().map(u32::to_string).collect::<Vec<_>>().join(" → ");
        item(format!("Anim2dEventFunction_{}", candidate.function), None, candidate.function, format!("Script slots {order}"))
    }).collect()
}

pub(super) fn command(name: &str, state: &mut EditorState, app: &mut App, event: &AnimationEventMarker2D) -> bool {
    if !matches!(name, BIND | REBIND | TARGET | INSPECT | STUB | FAULT) { return false; }
    let Some(owner) = state.anim2d.owner else { return true; };
    let result = receivers::receiver_status(state, app, owner, event);
    match name {
        BIND | REBIND => { receivers::open_binding_picker(state, app, owner, event.slot, name); }
        TARGET | INSPECT => if let Some(target) = result.target { receivers::reveal_target(state, app, target, name == INSPECT); },
        STUB => if let Some(target) = result.target { receivers::copy_handler_stub(state, app, target, event); },
        FAULT => if let Some((target, slot)) = result.target.zip(result.faulted_slots.first().copied()) { receivers::reveal_fault(state, app, target, slot); },
        _ => unreachable!(),
    }
    true
}
