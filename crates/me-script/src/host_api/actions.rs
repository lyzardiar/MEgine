use crate::ScriptActionState;
use me_ecs::World;
use me_platform::{
    KeyCode, MouseButton,
    action_eval::ActionEvaluator,
    action_model::{BindingError, ConflictPolicy, InputBinding, InputTrigger, ModifierMask},
};
#[cfg(not(target_arch = "wasm32"))]
use rquickjs::{Array, Ctx, Exception, IntoJs, Object, Value, object::Property};
#[cfg(not(target_arch = "wasm32"))]
use me_platform::action_rebind::RebindStatus;
use serde::{Deserialize, de::value::{Error, StrDeserializer}};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct ActionTransaction {
    // A callback shares the live snapshot until its first mutation. Dropping
    // the private evaluator also drops any staged edges and listener changes.
    pub(super) evaluator: Option<Arc<ActionEvaluator>>,
    changed: bool,
    save_requested: bool,
}

impl ActionTransaction {
    pub(super) fn capture(&mut self, state: &ScriptActionState) { self.evaluator = Some(state.snapshot()); }

    pub(super) fn commit(self, world: &mut World) {
        if (self.changed || self.save_requested) && let Some(mut state) = world.get_resource_mut::<ScriptActionState>() {
            state.commit(self.evaluator.filter(|_| self.changed), self.save_requested);
        }
    }

    pub(super) fn apply(&mut self, f: impl FnOnce(&mut ActionEvaluator) -> Result<(), BindingError>) -> Result<bool, String> {
        let evaluator = self.evaluator.as_mut().ok_or_else(|| "input actions are unavailable".to_owned())?;
        match f(Arc::make_mut(evaluator)) {
            Ok(()) => { self.changed = true; Ok(true) }
            Err(BindingError::SameMapExactConflict { .. }) => Ok(false),
            Err(error) => Err(error.to_string()),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn update(&mut self, ctx: &Ctx<'_>, f: impl FnOnce(&mut ActionEvaluator) -> Result<(), BindingError>) -> rquickjs::Result<bool> {
        self.apply(f).map_err(|error| Exception::throw_range(ctx, &error))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn is_write(op: &str) -> bool {
    matches!(op, "input.setActionMapEnabled" | "input.startInteractiveRebind" | "input.cancelInteractiveRebind" | "input.resolveRebindConflict" | "input.bindAction" | "input.resetActionBindings" | "input.resetActionMapBindings" | "input.saveInputOverrides")
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn dispatch<'js>(ctx: &Ctx<'js>, invocation: &mut super::Invocation, op: &str, args: Array<'js>) -> rquickjs::Result<Value<'js>> {
    let transaction = &mut invocation.actions;
    let evaluator = transaction.evaluator.as_deref();
    match op {
        "isActionPressed" | "wasActionJustPressed" | "wasActionJustReleased" | "wasActionJustCanceled" => {
            let id = string(ctx, &args, 0)?;
            return action_edge(evaluator, &id, op).into_js(ctx);
        }
        "isActionMapEnabled" => {
            let map = string(ctx, &args, 0)?;
            return evaluator.is_some_and(|evaluator| evaluator.is_action_map_enabled(&map)).into_js(ctx);
        }
        "getActionBindingLabel" => {
            let id = string(ctx, &args, 0)?;
            let slot = slot(ctx, &args, 1)?;
            return match evaluator.and_then(|evaluator| evaluator.effective_binding(&id, slot)) {
                Some(binding) => binding.label().into_js(ctx),
                None => Ok(Value::new_null(ctx.clone())),
            };
        }
        "getActionBindingState" => {
            let id = string(ctx, &args, 0)?;
            let slot = slot(ctx, &args, 1)?;
            let Some(bindings) = evaluator.map(ActionEvaluator::bindings) else { return Ok(Value::new_null(ctx.clone())); };
            let Some(default) = bindings.baseline_binding(&id, slot) else { return Ok(Value::new_null(ctx.clone())); };
            let value = Object::new(ctx.clone())?;
            value.set("defaultLabel", default.label())?;
            value.set("label", bindings.effective_binding(&id, slot).unwrap_or(default).label())?;
            value.set("custom", bindings.explicit_binding(&id, slot).is_some())?;
            if let Some(owner) = bindings.cross_map_binding_owner(&id, slot) { value.set("sharedWith", owner)?; }
            return Ok(value.into_value());
        }
        "getRebindState" => return rebind_state(ctx, evaluator),
        "hasCorruptInputOverrides" => return evaluator.is_some_and(|eval| eval.bindings().has_corrupt_overrides()).into_js(ctx),
        "setActionMapEnabled" => {
            let map = string(ctx, &args, 0)?;
            let enabled = argument(ctx, &args, 1)?.as_bool().ok_or_else(|| Exception::throw_type(ctx, "expected a boolean enabled flag"))?;
            transaction.update(ctx, |evaluator| evaluator.set_action_map_enabled(&map, enabled))?;
        }
        "startInteractiveRebind" => {
            let id = string(ctx, &args, 0)?;
            let slot = slot(ctx, &args, 1)?;
            let policy = policy(ctx, &args, 2)?;
            transaction.update(ctx, |evaluator| evaluator.start_interactive_rebind(&id, slot, policy, None))?;
        }
        "cancelInteractiveRebind" => {
            if evaluator.is_some_and(|eval| eval.rebind_owns_input() || eval.rebind_owns_escape()) {
                transaction.update(ctx, |evaluator| { evaluator.cancel_interactive_rebind(); Ok(()) })?;
            }
        }
        "resolveRebindConflict" => {
            let policy = policy(ctx, &args, 0)?;
            if policy == ConflictPolicy::Reject { return Err(Exception::throw_range(ctx, "expected Swap or UnbindExisting")); }
            if !evaluator.is_some_and(ActionEvaluator::rebind_owns_escape) { return false.into_js(ctx); }
            return transaction.update(ctx, |eval| eval.resolve_rebind_conflict(policy).map(|_| ()))?.into_js(ctx);
        }
        "bindAction" => {
            let id = string(ctx, &args, 0)?;
            let slot = slot(ctx, &args, 1)?;
            let spec = string(ctx, &args, 2)?;
            let binding = parse_binding(&spec).ok_or_else(|| Exception::throw_range(ctx, "invalid input binding spec"))?;
            let policy = policy(ctx, &args, 3)?;
            return transaction.update(ctx, |evaluator| evaluator.bind_action(&id, slot, binding, policy))?.into_js(ctx);
        }
        "resetActionBindings" => {
            let id = argument(ctx, &args, 0)?;
            let slot_value = argument(ctx, &args, 1)?;
            if id.is_undefined() {
                if !slot_value.is_undefined() { return Err(Exception::throw_type(ctx, "a binding slot requires an action ID")); }
                if evaluator.is_some() { transaction.update(ctx, |evaluator| evaluator.reset_all_bindings(None))?; }
            } else {
                let id = required_string(ctx, id)?;
                if slot_value.is_undefined() {
                    transaction.update(ctx, |evaluator| evaluator.reset_action_bindings(&id))?;
                } else {
                    let slot = checked_slot(ctx, slot_value)?;
                    transaction.update(ctx, |evaluator| evaluator.reset_binding_slot(&id, slot))?;
                }
            }
        }
        "resetActionMapBindings" => {
            let map = string(ctx, &args, 0)?;
            transaction.update(ctx, |eval| eval.reset_all_bindings(Some(&map)))?;
        }
        "saveInputOverrides" => transaction.save_requested = evaluator.is_some(),
        _ => return Err(Exception::throw_type(ctx, "unknown input action operation")),
    }
    Ok(Value::new_undefined(ctx.clone()))
}

#[cfg(not(target_arch = "wasm32"))]
fn argument<'js>(ctx: &Ctx<'js>, args: &Array<'js>, i: usize) -> rquickjs::Result<Value<'js>> {
    if i < args.len() { args.get(i) } else { Ok(Value::new_undefined(ctx.clone())) }
}

#[cfg(not(target_arch = "wasm32"))]
fn required_string(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<String> {
    value.as_string().ok_or_else(|| Exception::throw_type(ctx, "expected a string"))?.to_string()
}

#[cfg(not(target_arch = "wasm32"))]
fn string<'js>(ctx: &Ctx<'js>, args: &Array<'js>, i: usize) -> rquickjs::Result<String> {
    required_string(ctx, argument(ctx, args, i)?)
}

#[cfg(not(target_arch = "wasm32"))]
fn slot<'js>(ctx: &Ctx<'js>, args: &Array<'js>, i: usize) -> rquickjs::Result<usize> {
    checked_slot(ctx, argument(ctx, args, i)?)
}

#[cfg(not(target_arch = "wasm32"))]
fn checked_slot(ctx: &Ctx<'_>, value: Value<'_>) -> rquickjs::Result<usize> {
    match value.as_number() {
        Some(0.0) => Ok(0),
        Some(1.0) => Ok(1),
        Some(_) => Err(Exception::throw_range(ctx, "binding slot must be 0 or 1")),
        None => Err(Exception::throw_type(ctx, "binding slot must be a number")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn policy<'js>(ctx: &Ctx<'js>, args: &Array<'js>, i: usize) -> rquickjs::Result<ConflictPolicy> {
    let value = argument(ctx, args, i)?;
    if value.is_undefined() { return Ok(ConflictPolicy::Reject); }
    conflict_policy(&required_string(ctx, value)?).ok_or_else(|| Exception::throw_range(ctx, "invalid rebind conflict policy"))
}

pub(super) fn action_edge(evaluator: Option<&ActionEvaluator>, id: &str, op: &str) -> bool {
    let state = evaluator.and_then(|evaluator| evaluator.state(id)).unwrap_or_default();
    match op {
        "isActionPressed" => state.is_pressed,
        "wasActionJustPressed" => state.just_pressed,
        "wasActionJustReleased" => state.just_released,
        _ => state.just_canceled,
    }
}

pub(super) fn conflict_policy(spec: &str) -> Option<ConflictPolicy> {
    match spec {
        "Reject" => Some(ConflictPolicy::Reject),
        "Swap" => Some(ConflictPolicy::Swap),
        "UnbindExisting" => Some(ConflictPolicy::UnbindExisting),
        _ => None,
    }
}

pub(super) fn parse_binding(spec: &str) -> Option<InputBinding> {
    let mut parts = spec.rsplit('+').map(str::trim);
    let name = parts.next()?;
    let trigger = if name == "Unbound" {
        InputTrigger::Unbound
    } else if let Some(button) = name.strip_prefix("Gamepad:") {
        InputTrigger::GamepadButton(me_platform::GamepadButton::deserialize(StrDeserializer::<Error>::new(button)).ok()?)
    } else if let Some(axis) = name.strip_prefix("GamepadAxis:") {
        let (axis, direction) = axis.split_once(':')?;
        let axis = me_platform::GamepadAxis::deserialize(StrDeserializer::<Error>::new(axis)).ok()?;
        let direction = me_platform::AxisDirection::deserialize(StrDeserializer::<Error>::new(direction)).ok()?;
        InputTrigger::GamepadAxis(axis, direction)
    } else if let Some(button) = name.strip_prefix("Mouse") {
        InputTrigger::Mouse(MouseButton::deserialize(StrDeserializer::<Error>::new(button)).ok()?)
    } else {
        let key = name.strip_prefix("Key").filter(|key| key.len() == 1).unwrap_or(name);
        InputTrigger::Key(KeyCode::deserialize(StrDeserializer::<Error>::new(key)).ok()?)
    };
    let mut modifiers = ModifierMask::NONE;
    for part in parts {
        let flag = match part {
            "Ctrl" | "Control" => &mut modifiers.ctrl,
            "Shift" => &mut modifiers.shift,
            "Alt" => &mut modifiers.alt,
            _ => return None,
        };
        if std::mem::replace(flag, true) { return None; }
    }
    if trigger == InputTrigger::Unbound && modifiers != ModifierMask::NONE { return None; }
    Some(InputBinding { trigger, modifiers }.normalized())
}

#[cfg(not(target_arch = "wasm32"))]
fn rebind_state<'js>(ctx: &Ctx<'js>, evaluator: Option<&ActionEvaluator>) -> rquickjs::Result<Value<'js>> {
    let state = Object::new(ctx.clone())?;
    let name = match evaluator.map_or(&RebindStatus::Idle, ActionEvaluator::rebind_status) {
        RebindStatus::Idle => "Idle",
        RebindStatus::Listening { action_id, slot, held_modifiers } => {
            state.prop("actionId", Property::from(action_id.as_str()).enumerable())?;
            state.prop("slot", Property::from(*slot).enumerable())?;
            state.set("remainingFraction", evaluator.map_or(0.0, ActionEvaluator::rebind_remaining_fraction))?;
            state.set("unsupportedPhysicalKey", evaluator.is_some_and(ActionEvaluator::rebind_warned_unsupported))?;
            let modifiers = [(held_modifiers.ctrl, "Ctrl"), (held_modifiers.shift, "Shift"), (held_modifiers.alt, "Alt")];
            state.set("modifierLabel", modifiers.into_iter().filter_map(|(held, label)| held.then_some(label)).collect::<Vec<_>>().join(" + "))?;
            "Listening"
        }
        RebindStatus::Completed { action_id, slot, binding } => {
            state.prop("actionId", Property::from(action_id.as_str()).enumerable())?;
            state.prop("slot", Property::from(*slot).enumerable())?;
            state.prop("candidateLabel", Property::from(binding.label()).enumerable())?;
            "Completed"
        }
        RebindStatus::Canceled { reason } => {
            state.prop("reason", Property::from(format!("{reason:?}")).enumerable())?;
            "Canceled"
        }
        RebindStatus::RejectedConflict { action_id, slot, candidate, conflicting_action, conflicting_slot } => {
            state.set("actionId", action_id.as_str())?;
            state.set("slot", *slot)?;
            state.prop("candidateLabel", Property::from(candidate.label()).enumerable())?;
            state.prop("conflictingAction", Property::from(conflicting_action.as_str()).enumerable())?;
            state.set("conflictingSlot", *conflicting_slot)?;
            "Conflict"
        }
        RebindStatus::Failed { error } => {
            state.prop("reason", Property::from(error.to_string()).enumerable())?;
            "Canceled"
        }
    };
    state.prop("status", Property::from(name).enumerable())?;
    Ok(state.into_value())
}
