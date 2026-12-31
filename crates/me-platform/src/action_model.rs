//! Project action definitions and transactional user overrides.

use crate::input::{KeyCode, MouseButton};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

mod storage;
pub use storage::{ActionStorageError, INPUT_ACTIONS_PATH, INPUT_OVERRIDES_PATH};

pub const INPUT_ACTIONS_SCHEMA_VERSION: u32 = 1;
pub const SLOTS_PER_ACTION: usize = 2;
type SlotKey = (usize, usize, usize);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct ModifierMask {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl ModifierMask {
    pub const NONE: Self = Self { ctrl: false, shift: false, alt: false };

    pub fn from_held(mut is_held: impl FnMut(KeyCode) -> bool) -> Self {
        use KeyCode::*;
        Self { ctrl: is_held(ControlLeft) || is_held(ControlRight), shift: is_held(ShiftLeft) || is_held(ShiftRight), alt: is_held(AltLeft) || is_held(AltRight) }
    }

    pub fn without_trigger(mut self, trigger: InputTrigger) -> Self {
        use KeyCode::*;
        match trigger {
            InputTrigger::Key(ControlLeft | ControlRight) => self.ctrl = false,
            InputTrigger::Key(ShiftLeft | ShiftRight) => self.shift = false,
            InputTrigger::Key(AltLeft | AltRight) => self.alt = false,
            InputTrigger::Unbound => return Self::NONE,
            _ => {}
        }
        self
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub enum InputTrigger {
    #[default]
    Unbound,
    Key(KeyCode),
    Mouse(MouseButton),
    GamepadButton(crate::GamepadButton),
    GamepadAxis(crate::GamepadAxis, crate::AxisDirection),
}

impl InputTrigger {
    pub fn is_modifier(self) -> bool {
        use KeyCode::*;
        matches!(self, Self::Key(ControlLeft | ControlRight | ShiftLeft | ShiftRight | AltLeft | AltRight))
    }

    pub fn is_supported(self) -> bool {
        !matches!(self, Self::Key(KeyCode::Other(_)) | Self::GamepadAxis(crate::GamepadAxis::LeftTrigger | crate::GamepadAxis::RightTrigger, crate::AxisDirection::Negative))
    }

    pub fn gamepad_triggers() -> impl Iterator<Item = Self> {
        use crate::{AxisDirection::{Negative, Positive}, GamepadAxis, GamepadButton};
        GamepadButton::ALL.into_iter().map(Self::GamepadButton)
            .chain(GamepadAxis::ALL.into_iter().flat_map(|axis| [Negative, Positive].map(|direction| Self::GamepadAxis(axis, direction))))
            .filter(|trigger| trigger.is_supported())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct InputBinding {
    pub trigger: InputTrigger,
    #[serde(default)]
    pub modifiers: ModifierMask,
}

impl InputBinding {
    pub const UNBOUND: Self = Self::new(InputTrigger::Unbound);

    pub const fn new(trigger: InputTrigger) -> Self { Self { trigger, modifiers: ModifierMask::NONE } }

    pub fn normalized(self) -> Self { Self { modifiers: self.modifiers.without_trigger(self.trigger), ..self } }

    pub fn label(self) -> String {
        let binding = self.normalized();
        let mut label = String::new();
        for (enabled, name) in [(binding.modifiers.ctrl, "Ctrl + "), (binding.modifiers.shift, "Shift + "), (binding.modifiers.alt, "Alt + ")] {
            if enabled { label.push_str(name); }
        }
        label.push_str(&match binding.trigger {
            InputTrigger::Key(key) => format!("{key:?}"),
            InputTrigger::Mouse(button) => format!("Mouse {button:?}"),
            InputTrigger::GamepadButton(button) => format!("Gamepad {button:?}"),
            InputTrigger::GamepadAxis(axis, direction) => format!("Gamepad {axis:?} {direction:?}"),
            InputTrigger::Unbound => "Unbound".into(),
        });
        label
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct ActionDef {
    pub name: String,
    pub bindings: [InputBinding; SLOTS_PER_ACTION],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct ActionMapDef {
    pub name: String,
    #[serde(default = "default_true")]
    pub default_enabled: bool,
    pub actions: Vec<ActionDef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct InputActionAsset {
    #[serde(default = "schema_v1")]
    pub schema_version: u32,
    pub maps: Vec<ActionMapDef>,
}

fn default_true() -> bool { true }
fn schema_v1() -> u32 { INPUT_ACTIONS_SCHEMA_VERSION }

impl InputActionAsset {
    pub fn encode_bin(&self) -> Result<Vec<u8>, String> {
        let payload = rkyv::to_bytes::<rkyv::rancor::Error>(self).map_err(|err| err.to_string())?;
        let mut out = Vec::with_capacity(me_base::MEBIN_MAGIC.len() + payload.len());
        out.extend_from_slice(me_base::MEBIN_MAGIC);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn decode_bytes(bytes: &[u8]) -> Result<Self, String> {
        if let Some(payload) = bytes.strip_prefix(me_base::MEBIN_MAGIC) {
            let mut aligned = rkyv::util::AlignedVec::<16>::new();
            let payload = if payload.as_ptr().align_offset(16) == 0 {
                payload
            } else {
                aligned.extend_from_slice(payload);
                aligned.as_slice()
            };
            return rkyv::from_bytes::<Self, rkyv::rancor::Error>(payload).map_err(|err| err.to_string());
        }
        #[cfg(feature = "ron-format")]
        {
            let text = std::str::from_utf8(bytes).map_err(|err| err.to_string())?;
            return ron::from_str(text).map_err(|err| err.to_string());
        }
        #[cfg(not(feature = "ron-format"))]
        {
            Err("RON format support is disabled; expected MEBIN01 binary input actions".into())
        }
    }

    pub fn builtin_default() -> Self {
        use InputTrigger::{Key, Mouse, Unbound};
        use KeyCode::*;
        let action = |name: &str, primary, secondary| ActionDef { name: name.into(), bindings: [InputBinding::new(primary), InputBinding::new(secondary)] };
        let mut special = action("SpecialInteract", Key(E), Unbound);
        special.bindings[0].modifiers.shift = true;
        let gameplay = vec![
            action("MoveUp", Key(W), Key(ArrowUp)), action("MoveDown", Key(S), Key(ArrowDown)),
            action("MoveLeft", Key(A), Key(ArrowLeft)), action("MoveRight", Key(D), Key(ArrowRight)),
            action("Jump", Key(Space), Unbound), action("Sprint", Key(ShiftLeft), Unbound),
            special, action("Interact", Key(E), Unbound),
            action("PrimaryFire", Mouse(MouseButton::Left), Key(J)), action("SecondaryAction", Mouse(MouseButton::Right), Key(K)),
        ];
        Self { schema_version: schema_v1(), maps: vec![
            ActionMapDef { name: "Gameplay".into(), default_enabled: true, actions: gameplay },
            ActionMapDef { name: "UI".into(), default_enabled: true, actions: vec![action("Pause", Key(Escape), Key(P)), action("Inventory", Key(I), Key(Tab))] },
        ] }
    }

    pub fn action(&self, id: &str) -> Option<&ActionDef> {
        let (m, a) = self.indices(id)?;
        Some(&self.maps[m].actions[a])
    }

    fn indices(&self, id: &str) -> Option<(usize, usize)> {
        let (map, action) = id.split_once('/')?;
        let m = self.maps.iter().position(|def| def.name == map)?;
        let a = self.maps[m].actions.iter().position(|def| def.name == action)?;
        Some((m, a))
    }

    fn at(&self, (m, a, s): SlotKey) -> InputBinding { self.maps[m].actions[a].bindings[s] }

    fn set(&mut self, (m, a, s): SlotKey, binding: InputBinding) { self.maps[m].actions[a].bindings[s] = binding; }

    fn slots(&self, m: usize) -> impl Iterator<Item = SlotKey> + use<> {
        (0..self.maps[m].actions.len()).flat_map(move |a| (0..SLOTS_PER_ACTION).map(move |s| (m, a, s)))
    }

    fn validate(&mut self) -> Result<bool, BindingError> {
        if self.schema_version != schema_v1() { return Err(BindingError::UnsupportedSchema(self.schema_version)); }
        let mut maps = HashSet::new();
        let mut duplicate = false;
        for map in &mut self.maps {
            if !valid_name(&map.name) || !maps.insert(&map.name) { return Err(BindingError::InvalidMap(map.name.clone())); }
            let mut actions = HashSet::new();
            let mut bindings = HashSet::new();
            for action in &mut map.actions {
                if !valid_name(&action.name) || !actions.insert(&action.name) { return Err(BindingError::InvalidAction(format!("{}/{}", map.name, action.name))); }
                for binding in &mut action.bindings {
                    *binding = validate_binding(*binding)?;
                    if binding.trigger != InputTrigger::Unbound && !bindings.insert(*binding) {
                        *binding = InputBinding::UNBOUND;
                        duplicate = true;
                    }
                }
            }
        }
        Ok(duplicate)
    }
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn validate_binding(binding: InputBinding) -> Result<InputBinding, BindingError> {
    if !binding.trigger.is_supported() { return Err(BindingError::UnsupportedPhysicalKey); }
    Ok(binding.normalized())
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ConflictPolicy {
    #[default]
    Reject,
    Swap,
    UnbindExisting,
}

#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
pub enum BindingError {
    #[error("UnknownOrInvalidActionId: {0}")]
    InvalidAction(String),
    #[error("unknown, invalid or duplicate action map: {0}")]
    InvalidMap(String),
    #[error("slot {0} is outside 0..2")]
    InvalidSlot(usize),
    #[error("UnsupportedPhysicalKey")]
    UnsupportedPhysicalKey,
    #[error("unsupported action schema version: {0}")]
    UnsupportedSchema(u32),
    #[error("SameMapExactConflict: {conflicting_action}, slot {conflicting_slot}")]
    SameMapExactConflict { conflicting_action: String, conflicting_slot: usize },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InputOverride {
    pub map: String,
    pub action: String,
    pub slot: usize,
    pub binding: InputBinding,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct UserInputOverrides {
    pub schema_version: u32,
    pub overrides: Vec<InputOverride>,
}

impl Default for UserInputOverrides {
    fn default() -> Self { Self { schema_version: schema_v1(), overrides: Vec::new() } }
}

/// Owns the normalized project baseline, sparse user edits, and a resolved view.
#[derive(Clone, Debug)]
pub struct ActionBindings {
    baseline: InputActionAsset,
    explicit: BTreeMap<SlotKey, InputBinding>,
    effective: InputActionAsset,
    corrupt_overrides: bool,
}

impl ActionBindings {
    pub fn new(mut baseline: InputActionAsset) -> Result<Self, BindingError> {
        if baseline.validate()? { tracing::warn!("DuplicateActionBinding"); }
        Ok(Self::from_validated(baseline))
    }

    fn from_validated(baseline: InputActionAsset) -> Self {
        Self { effective: baseline.clone(), baseline, explicit: BTreeMap::new(), corrupt_overrides: false }
    }

    pub fn baseline(&self) -> &InputActionAsset { &self.baseline }

    pub fn effective(&self) -> &InputActionAsset { &self.effective }

    pub fn has_corrupt_overrides(&self) -> bool { self.corrupt_overrides }

    pub fn acknowledge_saved_overrides(&mut self) { self.corrupt_overrides = false; }

    pub fn baseline_binding(&self, action_id: &str, slot: usize) -> Option<InputBinding> {
        Some(self.baseline.at(self.slot_key(action_id, slot).ok()?))
    }

    pub fn effective_binding(&self, action_id: &str, slot: usize) -> Option<InputBinding> {
        Some(self.effective.at(self.slot_key(action_id, slot).ok()?))
    }

    pub fn cross_map_binding_owner(&self, action_id: &str, slot: usize) -> Option<String> {
        let key = self.slot_key(action_id, slot).ok()?;
        let binding = self.effective.at(key);
        if binding.trigger == InputTrigger::Unbound { return None; }
        self.effective.maps.iter().enumerate().filter(|(index, _)| *index != key.0).find_map(|(_, map)| {
            map.actions.iter().find(|action| action.bindings.contains(&binding)).map(|action| format!("{}/{}", map.name, action.name))
        })
    }

    pub fn explicit_binding(&self, action_id: &str, slot: usize) -> Option<InputBinding> {
        self.explicit.get(&self.slot_key(action_id, slot).ok()?).copied()
    }

    pub fn overrides(&self) -> UserInputOverrides {
        let overrides = self.explicit.iter().map(|(&(m, a, slot), &binding)| {
            let map = &self.baseline.maps[m];
            InputOverride { map: map.name.clone(), action: map.actions[a].name.clone(), slot, binding }
        }).collect();
        UserInputOverrides { schema_version: schema_v1(), overrides }
    }

    pub(crate) fn slot_key(&self, action_id: &str, slot: usize) -> Result<SlotKey, BindingError> {
        let (m, a) = self.baseline.indices(action_id).ok_or_else(|| BindingError::InvalidAction(action_id.into()))?;
        if slot >= SLOTS_PER_ACTION { return Err(BindingError::InvalidSlot(slot)); }
        Ok((m, a, slot))
    }

    pub fn bind_action(&mut self, action_id: &str, slot: usize, binding: InputBinding, policy: ConflictPolicy) -> Result<(), BindingError> {
        let target = self.slot_key(action_id, slot)?;
        let binding = validate_binding(binding)?;
        let old = self.effective.at(target);
        if binding == old && binding == self.explicit.get(&target).copied().unwrap_or_else(|| self.baseline.at(target)) { return Ok(()); }
        if binding.trigger != InputTrigger::Unbound {
            if let Some(other) = self.effective.slots(target.0).find(|key| *key != target && self.effective.at(*key) == binding) {
                match policy {
                    ConflictPolicy::Reject => {
                        let map = &self.baseline.maps[other.0];
                        return Err(BindingError::SameMapExactConflict { conflicting_action: format!("{}/{}", map.name, map.actions[other.1].name), conflicting_slot: other.2 });
                    }
                    ConflictPolicy::Swap => self.set_explicit(other, old),
                    ConflictPolicy::UnbindExisting => self.set_explicit(other, InputBinding::UNBOUND),
                }
            }
        }
        self.set_explicit(target, binding);
        self.resolve();
        Ok(())
    }

    pub fn reset_binding_slot(&mut self, action_id: &str, slot: usize) -> Result<(), BindingError> {
        self.reset_slots(vec![self.slot_key(action_id, slot)?]);
        Ok(())
    }

    pub fn reset_action_bindings(&mut self, action_id: &str) -> Result<(), BindingError> {
        let (m, a, _) = self.slot_key(action_id, 0)?;
        self.reset_slots((0..SLOTS_PER_ACTION).map(|s| (m, a, s)).collect());
        Ok(())
    }

    pub fn reset_all_bindings(&mut self, map_name: Option<&str>) -> Result<(), BindingError> {
        if let Some(name) = map_name {
            let m = self.baseline.maps.iter().position(|map| map.name == name).ok_or_else(|| BindingError::InvalidMap(name.into()))?;
            self.explicit.retain(|&(map, _, _), _| map != m);
        } else {
            self.explicit.clear();
        }
        self.resolve();
        Ok(())
    }

    fn reset_slots(&mut self, mut pending: Vec<SlotKey>) {
        while let Some(key) = pending.pop() {
            self.explicit.remove(&key);
            let binding = self.baseline.at(key);
            if binding.trigger != InputTrigger::Unbound {
                let conflict = self.explicit.iter().find_map(|(&other, &value)| (other.0 == key.0 && value == binding).then_some(other));
                if let Some(other) = conflict { pending.push(other); }
            }
        }
        self.resolve();
    }

    fn set_explicit(&mut self, key: SlotKey, binding: InputBinding) {
        if self.baseline.at(key) == binding { self.explicit.remove(&key); } else { self.explicit.insert(key, binding); }
    }

    // Reserve explicit bindings first so a matching project default yields temporarily.
    fn resolve(&mut self) -> bool {
        self.effective.clone_from(&self.baseline);
        let mut displaced = false;
        for m in 0..self.baseline.maps.len() {
            let mut taken = HashSet::new();
            for (&key, &binding) in self.explicit.range((m, 0, 0)..=(m, usize::MAX, usize::MAX)) {
                self.effective.set(key, binding);
                if binding.trigger != InputTrigger::Unbound { taken.insert(binding); }
            }
            for key in self.baseline.slots(m) {
                let binding = self.baseline.at(key);
                if binding.trigger != InputTrigger::Unbound && !self.explicit.contains_key(&key) && !taken.insert(binding) {
                    self.effective.set(key, InputBinding::UNBOUND);
                    displaced = true;
                }
            }
        }
        displaced
    }
}
