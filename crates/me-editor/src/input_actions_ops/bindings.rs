pub use me_platform::action_model::{ActionBindings, BindingError, ConflictPolicy, InputBinding, InputTrigger, ModifierMask};

use me_platform::action_model::InputActionAsset;

/// Stable by name across row reordering. Re-resolve a selected slot after a rename.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct BindingSlot {
    pub map: String,
    pub action: String,
    pub index: usize,
}

impl BindingSlot {
    pub fn new(map: impl Into<String>, action: impl Into<String>, index: usize) -> Self {
        Self { map: map.into(), action: action.into(), index }
    }

    pub fn from_action_id(id: &str, index: usize) -> Option<Self> {
        let (map, action) = id.split_once('/')?;
        (!map.is_empty() && !action.is_empty() && !action.contains('/')).then(|| Self::new(map, action, index))
    }

    pub fn action_id(&self) -> String { format!("{}/{}", self.map, self.action) }
}

/// Query candidates against a draft's model or runtime bindings' effective model.
pub fn shared_trigger_slots(model: &InputActionAsset, target: &BindingSlot, binding: InputBinding) -> Vec<BindingSlot> {
    let binding = binding.normalized();
    if binding.trigger == InputTrigger::Unbound || !binding.trigger.is_supported() { return Vec::new(); }
    let mut shared = Vec::new();
    for map in model.maps.iter().filter(|map| map.name != target.map) {
        for action in &map.actions {
            for (index, &other) in action.bindings.iter().enumerate() {
                if other == binding { shared.push(BindingSlot::new(&map.name, &action.name, index)); }
            }
        }
    }
    shared
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotComparison {
    pub project_default: InputBinding,
    pub effective: InputBinding,
    /// Some(UNBOUND) marks a local clear. None may also be a displaced default.
    pub explicit: Option<InputBinding>,
}

impl SlotComparison {
    pub fn is_explicitly_cleared(self) -> bool { self.explicit == Some(InputBinding::UNBOUND) }
}

pub fn compare_binding(bindings: &ActionBindings, slot: &BindingSlot) -> Option<SlotComparison> {
    let id = slot.action_id();
    Some(SlotComparison {
        project_default: bindings.baseline_binding(&id, slot.index)?,
        effective: bindings.effective_binding(&id, slot.index)?,
        explicit: bindings.explicit_binding(&id, slot.index),
    })
}

#[derive(Clone, Copy, Debug)]
pub enum OverrideReset<'a> {
    Slot(&'a BindingSlot),
    Action { action_id: &'a str },
    Map(&'a str),
    All,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OverrideChange {
    pub slot: BindingSlot,
    pub before: SlotComparison,
    pub after: SlotComparison,
}

/// Restore the runtime layer in memory and return all changed slots, including linked conflict resets.
pub fn reset_overrides(bindings: &mut ActionBindings, scope: OverrideReset<'_>) -> Result<Vec<OverrideChange>, BindingError> {
    let before = bindings.clone();
    match scope {
        OverrideReset::Slot(slot) => bindings.reset_binding_slot(&slot.action_id(), slot.index)?,
        OverrideReset::Action { action_id } => bindings.reset_action_bindings(action_id)?,
        OverrideReset::Map(map) => bindings.reset_all_bindings(Some(map))?,
        OverrideReset::All => bindings.reset_all_bindings(None)?,
    }
    let mut changes = Vec::new();
    for map in &before.baseline().maps {
        for action in &map.actions {
            for index in 0..action.bindings.len() {
                let slot = BindingSlot::new(&map.name, &action.name, index);
                let Some(old) = compare_binding(&before, &slot) else { continue; };
                let Some(new) = compare_binding(bindings, &slot) else { continue; };
                if old != new { changes.push(OverrideChange { slot, before: old, after: new }); }
            }
        }
    }
    Ok(changes)
}
