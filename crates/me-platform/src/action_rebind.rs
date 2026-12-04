//! One-shot keyboard and mouse capture for interactive rebinding.

use crate::action_model::{BindingError, ConflictPolicy, InputBinding, InputTrigger, ModifierMask};
use crate::input::KeyCode;
use std::time::Duration;

pub const DEFAULT_REBIND_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RebindCancelReason {
    Escape,
    FocusLost,
    Interrupted,
    Explicit,
    Timeout,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum RebindStatus {
    #[default]
    Idle,
    Listening { action_id: String, slot: usize, held_modifiers: ModifierMask },
    Canceled { reason: RebindCancelReason },
    RejectedConflict { candidate: InputBinding, conflicting_action: String, conflicting_slot: usize },
    Completed { action_id: String, slot: usize, binding: InputBinding },
    Failed { error: BindingError },
}

#[derive(Clone, Debug, Default)]
pub struct RebindSession {
    status: RebindStatus,
    started_at: Duration,
    timeout: Duration,
    policy: ConflictPolicy,
    solo_modifier: Option<InputTrigger>,
    warned_unsupported: bool,
}

impl RebindSession {
    pub fn status(&self) -> &RebindStatus { &self.status }

    pub fn is_listening(&self) -> bool { matches!(self.status, RebindStatus::Listening { .. }) }

    pub(crate) fn start(&mut self, action_id: &str, slot: usize, policy: ConflictPolicy, held_modifiers: ModifierMask, now: Duration, timeout: Duration) {
        self.status = RebindStatus::Listening { action_id: action_id.into(), slot, held_modifiers };
        self.started_at = now;
        self.timeout = timeout;
        self.policy = policy;
        self.solo_modifier = None;
    }

    pub(crate) fn cancel(&mut self, reason: RebindCancelReason) {
        if self.is_listening() { self.status = RebindStatus::Canceled { reason }; }
    }

    pub(crate) fn tick(&mut self, now: Duration) {
        if now.saturating_sub(self.started_at) >= self.timeout { self.cancel(RebindCancelReason::Timeout); }
    }

    pub(crate) fn capture(&mut self, trigger: InputTrigger, pressed: bool, consumed: bool, held_count: usize, modifiers: ModifierMask) -> Option<InputBinding> {
        let RebindStatus::Listening { held_modifiers, .. } = &mut self.status else { return None; };
        *held_modifiers = modifiers;
        if !pressed {
            if self.solo_modifier != Some(trigger) { return None; }
            self.solo_modifier = None;
            return (!consumed).then(|| InputBinding::new(trigger));
        }
        self.solo_modifier = None;
        if consumed { return None; }
        if !trigger.is_supported() {
            if !self.warned_unsupported {
                tracing::warn!("UnsupportedPhysicalKey");
                self.warned_unsupported = true;
            }
            return None;
        }
        if trigger.is_modifier() {
            if held_count == 1 { self.solo_modifier = Some(trigger); }
            return None;
        }
        if trigger == InputTrigger::Key(KeyCode::Escape) && modifiers == ModifierMask::NONE {
            self.cancel(RebindCancelReason::Escape);
            return None;
        }
        Some(InputBinding { trigger, modifiers })
    }

    pub(crate) fn complete(&mut self, binding: InputBinding, apply: impl FnOnce(&str, usize, InputBinding, ConflictPolicy) -> Result<(), BindingError>) {
        let RebindStatus::Listening { action_id, slot, .. } = &self.status else { return; };
        self.status = match apply(action_id, *slot, binding, self.policy) {
            Ok(()) => RebindStatus::Completed { action_id: action_id.clone(), slot: *slot, binding },
            Err(BindingError::SameMapExactConflict { conflicting_action, conflicting_slot }) => RebindStatus::RejectedConflict { candidate: binding, conflicting_action, conflicting_slot },
            Err(error) => RebindStatus::Failed { error },
        };
    }
}
