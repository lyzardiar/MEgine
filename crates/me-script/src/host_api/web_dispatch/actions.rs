//! Browser input bindings use the shared callback transaction and evaluator.
use super::super::actions::{action_edge, conflict_policy, parse_binding};
use super::super::Invocation;
use crate::web_value::{JsResult, boolean, object, range_error, set, string, type_error};
use js_sys::{Array, Object};
use me_platform::{action_eval::ActionEvaluator, action_model::ConflictPolicy, action_rebind::RebindStatus};
use wasm_bindgen::{JsCast, JsValue};

pub(super) fn dispatch(invocation: &mut Invocation, op: &str, args: &JsValue) -> JsResult<JsValue> {
    if !Array::is_array(args) { return Err(type_error("expected input action arguments")); }
    let args: &Array = args.unchecked_ref();
    let id = |index| string(&args.get(index));
    let slot = |index| checked_slot(&args.get(index));
    let policy = |index| {
        let value = args.get(index);
        if value.is_undefined() { return Ok(ConflictPolicy::Reject); }
        conflict_policy(&string(&value)?).ok_or_else(|| range_error("invalid rebind conflict policy"))
    };
    let transaction = &mut invocation.actions;
    let evaluator = transaction.evaluator.as_deref();
    let update_error = |error: String| range_error(&error);

    match op {
        "isActionPressed" | "wasActionJustPressed" | "wasActionJustReleased" | "wasActionJustCanceled" => {
            return Ok(action_edge(evaluator, &id(0)?, op).into());
        }
        "isActionMapEnabled" => {
            let map = id(0)?;
            return Ok(evaluator.is_some_and(|evaluator| evaluator.is_action_map_enabled(&map)).into());
        }
        "getActionBindingLabel" => {
            let (id, slot) = (id(0)?, slot(1)?);
            let label = evaluator.and_then(|evaluator| evaluator.effective_binding(&id, slot)).map(|binding| binding.label());
            return Ok(label.map_or(JsValue::NULL, JsValue::from));
        }
        "getActionBindingState" => {
            let (id, slot) = (id(0)?, slot(1)?);
            let Some(bindings) = evaluator.map(ActionEvaluator::bindings) else { return Ok(JsValue::NULL); };
            let Some(default) = bindings.baseline_binding(&id, slot) else { return Ok(JsValue::NULL); };
            let state = object([
                ("defaultLabel", default.label().into()),
                ("label", bindings.effective_binding(&id, slot).unwrap_or(default).label().into()),
                ("custom", bindings.explicit_binding(&id, slot).is_some().into()),
            ])?;
            if let Some(owner) = bindings.cross_map_binding_owner(&id, slot) { set(&state, "sharedWith", owner)?; }
            return Ok(state);
        }
        "getRebindState" => return rebind_state(evaluator),
        "hasCorruptInputOverrides" => return Ok(evaluator.is_some_and(|eval| eval.bindings().has_corrupt_overrides()).into()),
        "setActionMapEnabled" => {
            let (map, enabled) = (id(0)?, boolean(&args.get(1))?);
            transaction.apply(|eval| eval.set_action_map_enabled(&map, enabled)).map_err(update_error)?;
        }
        "startInteractiveRebind" => {
            let (id, slot, policy) = (id(0)?, slot(1)?, policy(2)?);
            transaction.apply(|eval| eval.start_interactive_rebind(&id, slot, policy, None)).map_err(update_error)?;
        }
        "cancelInteractiveRebind" => {
            if evaluator.is_some_and(|eval| eval.rebind_owns_input() || eval.rebind_owns_escape()) {
                transaction.apply(|eval| { eval.cancel_interactive_rebind(); Ok(()) }).map_err(update_error)?;
            }
        }
        "resolveRebindConflict" => {
            let policy = policy(0)?;
            if policy == ConflictPolicy::Reject { return Err(range_error("expected Swap or UnbindExisting")); }
            if !evaluator.is_some_and(ActionEvaluator::rebind_owns_escape) { return Ok(false.into()); }
            return Ok(transaction.apply(|eval| eval.resolve_rebind_conflict(policy).map(|_| ())).map_err(update_error)?.into());
        }
        "bindAction" => {
            let (id, slot) = (id(0)?, slot(1)?);
            let binding = parse_binding(&string(&args.get(2))?).ok_or_else(|| range_error("invalid input binding spec"))?;
            let policy = policy(3)?;
            return Ok(transaction.apply(|eval| eval.bind_action(&id, slot, binding, policy)).map_err(update_error)?.into());
        }
        "resetActionBindings" => {
            let (id, slot) = (args.get(0), args.get(1));
            if id.is_undefined() {
                if !slot.is_undefined() { return Err(type_error("a binding slot requires an action ID")); }
                if evaluator.is_some() { transaction.apply(|eval| eval.reset_all_bindings(None)).map_err(update_error)?; }
            } else {
                let id = string(&id)?;
                if slot.is_undefined() {
                    transaction.apply(|eval| eval.reset_action_bindings(&id)).map_err(update_error)?;
                } else {
                    let slot = checked_slot(&slot)?;
                    transaction.apply(|eval| eval.reset_binding_slot(&id, slot)).map_err(update_error)?;
                }
            }
        }
        "resetActionMapBindings" => {
            let map = id(0)?;
            transaction.apply(|eval| eval.reset_all_bindings(Some(&map))).map_err(update_error)?;
        }
        "saveInputOverrides" => {} // Web overrides live for this session. No native override file is mounted.
        _ => return Err(type_error("unknown input action operation")),
    }
    Ok(JsValue::UNDEFINED)
}

fn checked_slot(value: &JsValue) -> JsResult<usize> {
    match value.as_f64() {
        Some(0.0) => Ok(0),
        Some(1.0) => Ok(1),
        Some(_) => Err(range_error("binding slot must be 0 or 1")),
        None => Err(type_error("binding slot must be a number")),
    }
}

fn rebind_state(evaluator: Option<&ActionEvaluator>) -> JsResult<JsValue> {
    let state: JsValue = Object::new().into();
    let status = match evaluator.map_or(&RebindStatus::Idle, ActionEvaluator::rebind_status) {
        RebindStatus::Idle => "Idle",
        RebindStatus::Listening { action_id, slot, held_modifiers } => {
            set(&state, "actionId", action_id.as_str())?;
            set(&state, "slot", *slot as u32)?;
            set(&state, "remainingFraction", evaluator.map_or(0.0, ActionEvaluator::rebind_remaining_fraction))?;
            set(&state, "unsupportedPhysicalKey", evaluator.is_some_and(ActionEvaluator::rebind_warned_unsupported))?;
            let modifiers = [(held_modifiers.ctrl, "Ctrl"), (held_modifiers.shift, "Shift"), (held_modifiers.alt, "Alt")];
            let label = modifiers.into_iter().filter_map(|(held, label)| held.then_some(label)).collect::<Vec<_>>().join(" + ");
            set(&state, "modifierLabel", label)?;
            "Listening"
        }
        RebindStatus::Completed { action_id, slot, binding } => {
            set(&state, "actionId", action_id.as_str())?;
            set(&state, "slot", *slot as u32)?;
            set(&state, "candidateLabel", binding.label())?;
            "Completed"
        }
        RebindStatus::Canceled { reason } => {
            set(&state, "reason", format!("{reason:?}"))?;
            "Canceled"
        }
        RebindStatus::RejectedConflict { action_id, slot, candidate, conflicting_action, conflicting_slot } => {
            set(&state, "actionId", action_id.as_str())?;
            set(&state, "slot", *slot as u32)?;
            set(&state, "candidateLabel", candidate.label())?;
            set(&state, "conflictingAction", conflicting_action.as_str())?;
            set(&state, "conflictingSlot", *conflicting_slot as u32)?;
            "Conflict"
        }
        RebindStatus::Failed { error } => {
            set(&state, "reason", error.to_string())?;
            "Canceled"
        }
    };
    set(&state, "status", status)?;
    Ok(state)
}
