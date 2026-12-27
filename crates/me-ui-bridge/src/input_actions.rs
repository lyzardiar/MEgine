//! Shared five-layer routing for ordered host input.

use crate::canvas_replay::{CanvasEvent, KeyPhase};
use crate::{CanvasNavConsumption, CanvasRuntime, PointerAction};
use me_ecs::World;
use me_platform::action_eval::ActionEvaluator;
use me_platform::action_model::{InputTrigger, ModifierMask};
use me_platform::input::InputEdge;
use me_platform::{Modifiers, MouseButton};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Borrow the evaluator from the host's ScriptActionState. The router drops this
/// borrow before dispatching Canvas callbacks, which can mutate that same state.
pub type ActionEvaluatorAccess = fn(&mut World) -> Option<&mut ActionEvaluator>;

#[derive(Default)]
pub struct CanvasActionFeedback {
    pub pointer_consumed: bool,
    /// Focused text input or active IME composition after this dispatch.
    pub text_editing: bool,
    pub nav: CanvasNavConsumption,
}

impl CanvasActionFeedback {
    pub fn from_canvas(canvas: &CanvasRuntime, pointer_consumed: bool, nav: CanvasNavConsumption) -> Self {
        Self { pointer_consumed, text_editing: canvas.focused_input().is_some() || canvas.input_is_composing(), nav }
    }
}

/// Owned by the host alongside its Canvas input adapter. Starts with capture
/// disabled. The host supplies Player window state or Editor Game capture state.
pub struct GameActionRuntime {
    enabled: bool,
    focused: bool,
    text_editing: bool,
    modifiers: Modifiers,
    mouse_presses: HashMap<MouseButton, bool>,
    rebind_holds: HashSet<InputTrigger>,
}

impl Default for GameActionRuntime {
    fn default() -> Self {
        Self { enabled: false, focused: true, text_editing: false, modifiers: Modifiers::default(),
            mouse_presses: HashMap::new(), rebind_holds: HashSet::new() }
    }
}

impl GameActionRuntime {
    pub fn is_active(&self) -> bool { self.enabled && self.focused }

    /// Call once before input dispatch, including frames with no physical edges.
    /// Read the shared evaluator after routing and before fixed/script updates.
    pub fn begin_frame(&self, world: &mut World, actions: ActionEvaluatorAccess, frame: u64, now: Duration) {
        if let Some(eval) = actions(world) {
            eval.begin_frame(frame, now);
            eval.set_focused(self.is_active());
        }
    }

    /// Update capture/pause/stop before routing the next event. On release,
    /// clear host raw input, Canvas capture and IME in the callback.
    pub fn set_enabled(&mut self, world: &mut World, actions: ActionEvaluatorAccess, enabled: bool, clear: impl FnOnce(&mut World)) {
        if self.enabled == enabled { return; }
        self.enabled = enabled;
        if let Some(eval) = actions(world) {
            if !enabled { eval.interrupt(); }
            eval.set_focused(self.is_active());
        }
        if !enabled {
            self.clear_ownership();
            clear(world);
        }
    }

    /// Publish feedback from Canvas work performed outside an individual raw
    /// event (for example navigation on a frame with no new input).
    pub fn sync_canvas(&mut self, world: &mut World, actions: ActionEvaluatorAccess, feedback: &CanvasActionFeedback) {
        self.text_editing = feedback.text_editing;
        let text = feedback.text_editing || feedback.nav.typed_chars || feedback.nav.ime;
        if !text && !feedback.nav.blocked && feedback.nav.keys.is_empty() { return; }
        if let Some(eval) = actions(world) {
            eval.cancel_where(|trigger| feedback.nav.blocked || match trigger {
                InputTrigger::Key(key) => text || feedback.nav.consumes_key(key),
                _ => false,
            });
        }
    }

    /// Call in physical arrival order. For Tap the callback receives Down
    /// then Up. Focus events always reach Canvas for lifecycle cleanup.
    /// A host-reserved event updates physical holds but skips Canvas and capture.
    /// Keep forwarding physical ups while gated so held inputs can become neutral.
    /// Send all positioned mouse edges as Pointer events for Canvas hit testing.
    /// Dispatch printable text from a native key sample in the same callback
    /// so an edge captured by rebinding cannot also type into Canvas.
    pub fn route_event<E>(&mut self, world: &mut World, actions: ActionEvaluatorAccess, event: CanvasEvent, host_reserved: bool,
        mut canvas: impl FnMut(&mut World, CanvasEvent) -> Result<CanvasActionFeedback, E>) -> Result<(), E>
    {
        if let CanvasEvent::Key { key, phase: KeyPhase::Tap, modifiers } = event {
            self.route_one(world, actions, CanvasEvent::Key { key, phase: KeyPhase::Down, modifiers }, host_reserved, &mut canvas)?;
            self.route_one(world, actions, CanvasEvent::Key { key, phase: KeyPhase::Up, modifiers }, host_reserved, &mut canvas)
        } else {
            self.route_one(world, actions, event, host_reserved, &mut canvas)
        }
    }

    fn route_one<E>(&mut self, world: &mut World, actions: ActionEvaluatorAccess, event: CanvasEvent, host_reserved: bool,
        canvas: &mut impl FnMut(&mut World, CanvasEvent) -> Result<CanvasActionFeedback, E>) -> Result<(), E>
    {
        if matches!(event, CanvasEvent::FocusLost | CanvasEvent::FocusGained) {
            self.focused = matches!(event, CanvasEvent::FocusGained);
            if !self.focused { self.clear_ownership(); }
            if let Some(eval) = actions(world) { eval.set_focused(self.is_active()); }
            let feedback = canvas(world, event)?;
            if self.is_active() { self.sync_canvas(world, actions, &feedback); }
            return Ok(());
        }

        let (edge, repeat, sample) = match event {
            CanvasEvent::Key { key, phase, modifiers } =>
                (Some(InputEdge::Key { key, pressed: phase != KeyPhase::Up }), phase == KeyPhase::Repeat, modifiers),
            CanvasEvent::Pointer(PointerAction::Press(button), _) | CanvasEvent::MouseButton(button, true) =>
                (Some(InputEdge::Mouse { button, pressed: true }), false, Modifiers::default()),
            CanvasEvent::Pointer(PointerAction::Release(button), _) | CanvasEvent::MouseButton(button, false) =>
                (Some(InputEdge::Mouse { button, pressed: false }), false, Modifiers::default()),
            _ => (None, false, Modifiers::default()),
        };
        let hardware = ModifierMask { shift: sample.shift || self.modifiers.shift, ctrl: sample.ctrl || self.modifiers.ctrl, alt: sample.alt || self.modifiers.alt };
        if !self.is_active() || host_reserved {
            if let Some(eval) = actions(world) {
                if !self.is_active() { eval.set_focused(false); }
                if let Some(edge) = edge.filter(|_| !repeat) { eval.process_edge_with_modifiers(edge, true, hardware); }
            }
            if let Some(InputEdge::Mouse { button, pressed: false }) = edge { self.mouse_presses.remove(&button); }
            if let Some((trigger, false)) = edge.map(trigger_edge) { self.rebind_holds.remove(&trigger); }
            return Ok(());
        }

        if let CanvasEvent::Modifiers(modifiers) = event { self.modifiers = modifiers; }
        let listening = actions(world).is_some_and(|eval| eval.rebind_owns_input());
        // A scene can opt a visible Canvas button into L1 listening cancellation.
        // All other pointer presses remain binding candidates.
        if listening && let CanvasEvent::Pointer(PointerAction::Press(MouseButton::Left), Some(position)) = event
            && world.get_resource::<CanvasRuntime>().and_then(|canvas| canvas.frame().hit_test(position))
                .and_then(|hit| hit.button).is_some_and(|button| world.get::<me_scene::SceneTag>(button).is_some_and(|tag| tag.0 == "InputRebindCancel"))
        {
            self.rebind_holds.insert(InputTrigger::Mouse(MouseButton::Left));
            if let Some(eval) = actions(world) {
                eval.cancel_interactive_rebind();
                eval.process_edge_with_modifiers(InputEdge::Mouse { button: MouseButton::Left, pressed: true }, true, hardware);
            }
            return Ok(());
        }
        let conflict_escape = hardware == ModifierMask::NONE
            && matches!(edge, Some(InputEdge::Key { key: me_platform::KeyCode::Escape, pressed: true }))
            && actions(world).is_some_and(|eval| eval.rebind_owns_escape());
        let rebind_edge = listening || conflict_escape;
        if let Some(edge) = edge {
            let (trigger, pressed) = trigger_edge(edge);
            let captured = if pressed {
                if rebind_edge && !repeat { self.rebind_holds.insert(trigger); }
                self.rebind_holds.contains(&trigger)
            } else {
                self.rebind_holds.remove(&trigger)
            };
            if rebind_edge || captured {
                if let InputEdge::Mouse { button, pressed: false } = edge { self.mouse_presses.remove(&button); }
                if let Some(eval) = actions(world).filter(|_| !repeat) { eval.process_edge_with_modifiers(edge, !rebind_edge, hardware); }
                return Ok(());
            }
        } else if listening && matches!(event, CanvasEvent::Text(_) | CanvasEvent::Ime(_) | CanvasEvent::Modifiers(_)) {
            return Ok(());
        }

        let was_editing = self.text_editing;
        let pointer_cancel = matches!(event, CanvasEvent::Pointer(PointerAction::Cancel, _));
        let feedback = canvas(world, event)?;
        self.sync_canvas(world, actions, &feedback);
        if pointer_cancel {
            if let Some(eval) = actions(world) { eval.cancel_where(|trigger| matches!(trigger, InputTrigger::Mouse(_))); }
        }
        let consumed = match edge {
            Some(InputEdge::Key { key, .. }) => was_editing || feedback.text_editing || feedback.nav.typed_chars || feedback.nav.ime || feedback.nav.consumes_key(key),
            Some(InputEdge::Mouse { button, pressed }) => {
                if pressed { *self.mouse_presses.entry(button).or_insert(feedback.pointer_consumed) }
                else { self.mouse_presses.remove(&button).unwrap_or_default() }
            }
            None => false,
        };
        if let (Some(edge), Some(eval)) = (edge.filter(|_| !repeat), actions(world)) {
            // A Canvas callback can open a listener. The current edge already
            // went to Canvas, so only a subsequent edge can become a candidate.
            eval.process_edge_with_modifiers(edge, consumed || feedback.nav.blocked || eval.rebind_owns_input(), hardware);
        }
        Ok(())
    }

    fn clear_ownership(&mut self) {
        self.mouse_presses.clear();
        self.rebind_holds.clear();
        self.modifiers = Modifiers::default();
        self.text_editing = false;
    }
}

fn trigger_edge(edge: InputEdge) -> (InputTrigger, bool) {
    match edge {
        InputEdge::Key { key, pressed } => (InputTrigger::Key(key), pressed),
        InputEdge::Mouse { button, pressed } => (InputTrigger::Mouse(button), pressed),
    }
}
