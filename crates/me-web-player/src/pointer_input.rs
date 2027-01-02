//! Browser input normalization shared by the DOM adapter and headless tests.

use std::collections::{HashSet, VecDeque};

use me_platform::{KeyCode, Modifiers, MouseButton, input::InputEdge};
use me_ui_bridge::{CanvasPointerSample, CanvasTouchEvent, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasViewport, MOUSE_POINTER_ID, PointerAction};

pub(crate) const WEB_VIEW: u64 = 1;
const WEB_WINDOW: u64 = 1;
// DOM button IDs and the distinct bits in MouseEvent.buttons.
const MOUSE_BUTTONS: [(i16, u16, MouseButton); 5] = [(0, 1, MouseButton::Left), (1, 4, MouseButton::Middle), (2, 2, MouseButton::Right), (3, 8, MouseButton::Back), (4, 16, MouseButton::Forward)];

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum ContactSource { Touch, Pen }

pub(crate) enum QueuedInput {
    Mouse(CanvasPointerSample, CanvasViewport, Modifiers),
    Contact(CanvasTouchEvent, CanvasViewport),
    Wheel(me_ui_bridge::CanvasWheelSample, CanvasViewport),
    MouseLeft,
    Key { key: KeyCode, pressed: bool, modifiers: Modifiers },
    Modifiers(Modifiers),
    MouseCancelled(CanvasPointerSample, CanvasViewport, u16),
    FocusLost(Vec<CanvasTouchEvent>, Vec<InputEdge>),
    FocusGained,
}

pub(crate) struct DomPointerSample<'a> {
    pub source: &'a str,
    pub raw_id: i32,
    pub phase: CanvasTouchPhase,
    pub position: Option<[f32; 2]>,
    pub time: u64,
    pub lost_capture: bool,
    pub button: i16,
    pub buttons: u16,
    pub modifiers: Modifiers,
}

pub(crate) struct PointerQueue {
    pending: VecDeque<QueuedInput>,
    contacts: CanvasTouchInput<ContactSource>,
    viewport: CanvasViewport,
    mouse_capture: Option<i32>,
    mouse_buttons: u16,
    keys: HashSet<KeyCode>,
    canvas_focused: bool,
    focused: bool,
    visible: bool,
}

impl Default for PointerQueue {
    fn default() -> Self {
        Self { pending: VecDeque::new(), contacts: CanvasTouchInput::default(), viewport: CanvasViewport::from_target(0, 0, 1.0),
            mouse_capture: None, mouse_buttons: 0, keys: HashSet::new(), canvas_focused: false, focused: true, visible: true }
    }
}

impl PointerQueue {
    pub(crate) fn accepts_keyboard(&self) -> bool { self.canvas_focused && self.focused && self.visible }

    pub(crate) fn update_canvas_focus(&mut self, focused: bool, time: u64) -> Vec<i32> {
        if self.canvas_focused == focused { return Vec::new(); }
        self.canvas_focused = focused;
        if !self.focused || !self.visible { return Vec::new(); }
        if focused {
            self.pending.push_back(QueuedInput::FocusGained);
            Vec::new()
        } else {
            self.cancel_input(time)
        }
    }

    pub(crate) fn update_host(&mut self, focused: Option<bool>, visible: Option<bool>, time: u64) -> Vec<i32> {
        let was_active = self.focused && self.visible;
        if let Some(focused) = focused { self.focused = focused; }
        if let Some(visible) = visible { self.visible = visible; }
        if was_active && !(self.focused && self.visible) { return self.cancel_input(time); }
        if !was_active && self.accepts_keyboard() { self.pending.push_back(QueuedInput::FocusGained); }
        Vec::new()
    }

    fn cancel_input(&mut self, time: u64) -> Vec<i32> {
        let cancels = self.contacts.cancel_window(WEB_WINDOW, time);
        let captures = cancels.iter().map(|event| event.raw_id as i32).chain(self.mouse_capture.take()).collect();
        let buttons = std::mem::take(&mut self.mouse_buttons);
        let releases = self.keys.drain().map(|key| InputEdge::Key { key, pressed: false }).chain(mouse_neutral_edges(buttons)).collect();
        self.pending.push_back(QueuedInput::FocusLost(cancels, releases));
        captures
    }

    pub(crate) fn push_wheel(&mut self, sample: me_ui_bridge::CanvasWheelSample) {
        if self.focused && self.visible { self.pending.push_back(QueuedInput::Wheel(sample, self.viewport)); }
    }

    pub(crate) fn mouse_left(&mut self) { self.pending.push_back(QueuedInput::MouseLeft); }

    pub(crate) fn push_dom_key(&mut self, code: &str, pressed: bool, repeat: bool, modifiers: Modifiers) -> Option<KeyCode> {
        if !self.accepts_keyboard() { return None; }
        // Meta has a modifier bit but no portable physical KeyCode.
        if matches!(code, "MetaLeft" | "MetaRight") {
            if !repeat { self.pending.push_back(QueuedInput::Modifiers(modifiers)); }
            return None;
        }
        let key = physical_key(code)?;
        self.push_key(key, pressed, repeat, modifiers);
        Some(key)
    }

    fn push_key(&mut self, key: KeyCode, pressed: bool, repeat: bool, modifiers: Modifiers) {
        if !self.accepts_keyboard() || repeat { return; }
        let changed = if pressed { self.keys.insert(key) } else { self.keys.remove(&key) };
        if changed { self.pending.push_back(QueuedInput::Key { key, pressed, modifiers }); }
        else if !pressed && matches!(key, KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::ShiftLeft | KeyCode::ShiftRight | KeyCode::AltLeft | KeyCode::AltRight) {
            // The modifier may have been held before Canvas gained focus.
            self.pending.push_back(QueuedInput::Modifiers(modifiers));
        }
    }

    pub(crate) fn push(&mut self, sample: DomPointerSample<'_>) -> bool {
        if !self.focused || !self.visible { return false; }
        let DomPointerSample { source, raw_id, phase, position, time, .. } = sample;
        let viewport = self.viewport;
        match source {
            "mouse" => self.push_mouse(sample),
            "touch" | "pen" => {
                let device = if source == "touch" { ContactSource::Touch } else { ContactSource::Pen };
                let key = CanvasTouchKey { window: WEB_WINDOW, device, raw_id: i128::from(raw_id) };
                let down_view = position.filter(|point| viewport.is_valid() && point.iter().zip(viewport.target_size)
                    .all(|(&axis, size)| (0.0..size as f32).contains(&axis))).map(|_| WEB_VIEW);
                let Some(event) = self.contacts.ingest(key, phase, position, time, down_view) else { return false; };
                let capture = phase == CanvasTouchPhase::Down && event.view_id.is_some();
                self.pending.push_back(QueuedInput::Contact(event, viewport));
                capture
            }
            _ => false,
        }
    }

    fn push_mouse(&mut self, sample: DomPointerSample<'_>) -> bool {
        let DomPointerSample { raw_id, phase, position, time, lost_capture, button, buttons, modifiers, .. } = sample;
        let captured = self.mouse_capture == Some(raw_id);
        if self.mouse_capture.is_some() && !captured || lost_capture && !captured { return false; }
        let pointer = |action| CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time };
        if phase == CanvasTouchPhase::Cancel {
            self.mouse_capture = None;
            let held = std::mem::take(&mut self.mouse_buttons);
            self.pending.push_back(QueuedInput::MouseCancelled(pointer(PointerAction::Cancel), self.viewport, held));
            return false;
        }

        // Pointer down/up span the entire chord; additional button changes arrive as moves.
        let released = self.mouse_buttons & !buttons;
        for (_, mask, button) in MOUSE_BUTTONS {
            if released & mask != 0 {
                self.pending.push_back(QueuedInput::Mouse(pointer(PointerAction::Release(button)), self.viewport, modifiers));
            }
        }
        self.mouse_buttons &= !released;

        let press = MOUSE_BUTTONS.into_iter().find(|&(id, mask, _)| id == button && self.mouse_buttons & mask == 0
            && (phase == CanvasTouchPhase::Down || phase == CanvasTouchPhase::Move && captured && buttons & mask != 0));
        if let Some((_, mask, button)) = press {
            self.mouse_buttons |= mask;
            self.pending.push_back(QueuedInput::Mouse(pointer(PointerAction::Press(button)), self.viewport, modifiers));
        }
        if phase == CanvasTouchPhase::Move && released == 0 && press.is_none() {
            self.pending.push_back(QueuedInput::Mouse(pointer(PointerAction::Move), self.viewport, modifiers));
        }
        self.mouse_capture = (self.mouse_buttons != 0).then_some(raw_id);
        !captured && self.mouse_capture.is_some()
    }

    pub(crate) fn stop(&mut self) -> Vec<i32> {
        let captures = self.cancel_input(0);
        self.pending.clear();
        self.canvas_focused = false;
        self.focused = false;
        captures
    }

    pub(crate) fn take(&mut self, viewport: CanvasViewport) -> VecDeque<QueuedInput> {
        self.viewport = viewport;
        std::mem::take(&mut self.pending)
    }
}

pub(crate) fn mouse_neutral_edges(buttons: u16) -> impl Iterator<Item = InputEdge> {
    MOUSE_BUTTONS.into_iter().filter_map(move |(_, mask, button)| (buttons & mask != 0).then_some(InputEdge::Mouse { button, pressed: false }))
}

pub(crate) fn physical_key(code: &str) -> Option<KeyCode> {
    use KeyCode as K;
    Some(match code {
        "KeyA" => K::A, "KeyB" => K::B, "KeyC" => K::C, "KeyD" => K::D, "KeyE" => K::E, "KeyF" => K::F,
        "KeyG" => K::G, "KeyH" => K::H, "KeyI" => K::I, "KeyJ" => K::J, "KeyK" => K::K, "KeyL" => K::L,
        "KeyM" => K::M, "KeyN" => K::N, "KeyO" => K::O, "KeyP" => K::P, "KeyQ" => K::Q, "KeyR" => K::R,
        "KeyS" => K::S, "KeyT" => K::T, "KeyU" => K::U, "KeyV" => K::V, "KeyW" => K::W, "KeyX" => K::X, "KeyY" => K::Y, "KeyZ" => K::Z,
        "Digit0" => K::Digit0, "Digit1" => K::Digit1, "Digit2" => K::Digit2, "Digit3" => K::Digit3, "Digit4" => K::Digit4,
        "Digit5" => K::Digit5, "Digit6" => K::Digit6, "Digit7" => K::Digit7, "Digit8" => K::Digit8, "Digit9" => K::Digit9,
        "Space" => K::Space, "Enter" => K::Enter, "NumpadEnter" => K::NumpadEnter, "Escape" => K::Escape, "Tab" => K::Tab,
        "Backspace" => K::Backspace, "Delete" => K::Delete, "Home" => K::Home, "End" => K::End,
        "ArrowUp" => K::ArrowUp, "ArrowDown" => K::ArrowDown, "ArrowLeft" => K::ArrowLeft, "ArrowRight" => K::ArrowRight,
        "ShiftLeft" => K::ShiftLeft, "ShiftRight" => K::ShiftRight, "ControlLeft" => K::ControlLeft, "ControlRight" => K::ControlRight,
        "AltLeft" => K::AltLeft, "AltRight" => K::AltRight,
        "F1" => K::F1, "F2" => K::F2, "F3" => K::F3, "F4" => K::F4, "F5" => K::F5, "F6" => K::F6,
        "F7" => K::F7, "F8" => K::F8, "F9" => K::F9, "F10" => K::F10, "F11" => K::F11, "F12" => K::F12,
        _ => return None,
    })
}

pub(crate) fn css_pointer_position(client: [f64; 2], rect: [f64; 4], physical_size: [u32; 2]) -> Option<[f32; 2]> {
    let [left, top, width, height] = rect;
    if width <= 0.0 || height <= 0.0 || !rect.into_iter().all(f64::is_finite) { return None; }
    let point = [(client[0] - left) / width * f64::from(physical_size[0]),
        (client[1] - top) / height * f64::from(physical_size[1])].map(|axis| axis as f32);
    point.into_iter().all(f32::is_finite).then_some(point)
}

#[cfg(test)]
mod tests {
    use super::*;
    use CanvasTouchPhase::{Cancel, Down, Move, Up};

    fn viewport() -> CanvasViewport { CanvasViewport::from_target(300, 150, 1.5) }

    fn pointer(source: &str, raw_id: i32, phase: CanvasTouchPhase) -> DomPointerSample<'_> {
        DomPointerSample { source, raw_id, phase, position: Some([10.0, 20.0]), time: 2, lost_capture: false, button: if phase == Move { -1 } else { 0 }, buttons: u16::from(phase == Down), modifiers: Modifiers::default() }
    }

    #[test]
    fn css_coordinates_map_directly_to_backing_pixels() {
        let rect = [100.0, 200.0, 200.0, 100.0];
        assert_eq!(css_pointer_position([104.5, 202.0], rect, [300, 150]), Some([6.75, 3.0]));
        assert_eq!(css_pointer_position([50.0, 325.0], rect, [300, 150]), Some([-75.0, 187.5]));
        assert_eq!(css_pointer_position([300.0, 300.0], rect, [300, 150]), Some([300.0, 150.0]));
        assert_eq!(css_pointer_position([104.5, 202.0], [100.0, 200.0, 0.0, 100.0], [300, 150]), None);
        assert_eq!(css_pointer_position([f64::NAN, 202.0], rect, [300, 150]), None);
    }

    #[test]
    fn genuine_mouse_keeps_zero_and_dom_sign_and_device_are_distinct() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        for (source, raw_id) in [("touch", -7), ("touch", 7), ("pen", -7), ("mouse", 1)] {
            assert!(queue.push(pointer(source, raw_id, Down)));
        }
        assert!(!queue.push(pointer("", 1, Down)));
        let mut entries = queue.take(viewport());
        let mut ids = Vec::new();
        for raw_id in [-7, 7, -7] {
            let Some(QueuedInput::Contact(event, event_viewport)) = entries.pop_front() else { panic!("missing contact") };
            assert_eq!(event.raw_id, raw_id);
            assert_eq!(event_viewport, viewport());
            assert_eq!(event.view_id, Some(WEB_VIEW));
            assert_ne!(event.sample.pointer_id, MOUSE_POINTER_ID);
            assert!(!ids.contains(&event.sample.pointer_id));
            ids.push(event.sample.pointer_id);
        }
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, event_viewport, _)) if sample.pointer_id == MOUSE_POINTER_ID && event_viewport == viewport()));
        assert!(entries.is_empty());
    }

    #[test]
    fn capture_loss_is_per_contact_and_blur_preserves_queue_order() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        assert!(queue.push(pointer("touch", -3, Down)));
        assert!(queue.push(pointer("touch", 4, Down)));
        assert!(!queue.push(DomPointerSample { lost_capture: true, position: None, ..pointer("touch", -3, Cancel) }));
        assert!(!queue.push(pointer("touch", -3, Up)));
        assert!(!queue.push(pointer("touch", 4, Up)));
        assert!(!queue.push(DomPointerSample { lost_capture: true, position: None, ..pointer("touch", 4, Cancel) }));
        assert!(queue.push(pointer("touch", 4, Down)));
        assert!(queue.push(pointer("touch", -3, Down)));
        assert!(queue.push(pointer("mouse", 1, Down)));
        assert_eq!(queue.update_host(Some(false), None, 8), [4, -3, 1]);
        assert!(queue.update_host(None, Some(false), 9).is_empty());
        assert!(queue.update_host(Some(true), None, 10).is_empty());
        assert!(!queue.push(pointer("touch", -3, Down)));
        assert!(queue.update_host(None, Some(true), 11).is_empty());
        assert!(!queue.push(pointer("touch", 4, Up)));
        assert!(!queue.push(pointer("mouse", 1, Up)));
        assert!(queue.push(pointer("touch", 4, Down)));

        let mut entries = queue.take(viewport());
        for (phase, raw_id) in [(Down, -3), (Down, 4), (Cancel, -3), (Up, 4), (Down, 4), (Down, -3)] {
            assert!(matches!(entries.pop_front(), Some(QueuedInput::Contact(event, _)) if event.phase == phase && event.raw_id == raw_id));
        }
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, _)) if sample.action == PointerAction::Press(MouseButton::Left)));
        let Some(QueuedInput::FocusLost(cancelled, released)) = entries.pop_front() else { panic!("missing blur") };
        assert_eq!(released, [InputEdge::Mouse { button: MouseButton::Left, pressed: false }]);
        assert_eq!(cancelled.iter().map(|event| (event.phase, event.raw_id)).collect::<Vec<_>>(), [(Cancel, 4), (Cancel, -3)]);
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Contact(event, _)) if event.phase == Down && event.raw_id == 4));
        assert!(entries.is_empty());
    }

    #[test]
    fn outside_down_cannot_capture_when_contact_moves_inside() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        assert!(!queue.push(DomPointerSample { position: Some([300.0, 0.0]), ..pointer("touch", 7, Down) }));
        assert!(!queue.push(pointer("touch", 7, Move)));
        let entries = queue.take(viewport());
        assert_eq!(entries.len(), 2);
        assert!(entries.into_iter().all(|entry| matches!(entry, QueuedInput::Contact(event, _) if event.view_id.is_none())));
    }

    #[test]
    fn physical_keys_require_canvas_and_host_focus_and_cancel_on_hide() {
        let mut queue = PointerQueue::default();
        let mut other = PointerQueue::default();
        let w = physical_key("KeyW").unwrap();
        let mods = Modifiers { shift: true, ..Modifiers::default() };
        assert_eq!(w, KeyCode::W);
        assert_eq!(physical_key("NumpadEnter"), Some(KeyCode::NumpadEnter));
        assert_eq!(physical_key("ShiftRight"), Some(KeyCode::ShiftRight));
        assert_eq!(physical_key("w"), None);

        queue.push_key(w, true, false, mods);
        assert!(queue.take(viewport()).is_empty());
        assert!(queue.update_canvas_focus(true, 1).is_empty());
        queue.push_key(w, true, false, mods);
        queue.push_key(w, true, true, mods);
        queue.push_key(w, true, false, mods);
        other.push_key(w, true, false, mods);
        let mut entries = queue.take(viewport());
        assert!(matches!(entries.pop_front(), Some(QueuedInput::FocusGained)));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Key { key: KeyCode::W, pressed: true, modifiers }) if modifiers == mods));
        assert!(entries.is_empty());
        assert!(other.take(viewport()).is_empty());
        assert!(queue.take(viewport()).is_empty());
        queue.push_key(w, false, false, mods);
        assert!(matches!(queue.take(viewport()).pop_front(), Some(QueuedInput::Key { key: KeyCode::W, pressed: false, .. })));

        queue.push_key(w, true, false, mods);
        queue.update_host(None, Some(false), 2);
        queue.push_key(w, true, false, mods);
        queue.update_host(None, Some(true), 3);
        queue.push_key(w, true, true, mods);
        queue.push_key(w, false, false, mods);
        queue.push_key(w, true, false, mods);
        let mut entries = queue.take(viewport());
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Key { key: KeyCode::W, pressed: true, .. })));
        let Some(QueuedInput::FocusLost(touches, released)) = entries.pop_front() else { panic!("missing visibility cancellation") };
        assert!(touches.is_empty());
        assert_eq!(released, [InputEdge::Key { key: KeyCode::W, pressed: false }]);
        assert!(matches!(entries.pop_front(), Some(QueuedInput::FocusGained)));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Key { key: KeyCode::W, pressed: true, .. })));
        assert!(entries.is_empty());
        queue.update_canvas_focus(false, 4);
        assert!(!queue.accepts_keyboard());
    }

    #[test]
    fn stopping_releases_captures_and_discards_unrouted_input() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        queue.update_canvas_focus(true, 0);
        queue.push_key(KeyCode::W, true, false, Modifiers::default());
        assert!(queue.push(pointer("touch", -3, Down)));
        assert!(queue.push(pointer("mouse", 1, Down)));
        assert_eq!(queue.stop(), [-3, 1]);
        assert!(queue.take(viewport()).is_empty());
        assert!(!queue.accepts_keyboard());
        assert!(!queue.push(pointer("mouse", 1, Down)));
        assert!(queue.stop().is_empty());
    }

    #[test]
    fn meta_edges_update_modifiers_without_creating_a_physical_key() {
        let mut queue = PointerQueue::default();
        let meta = Modifiers { super_key: true, ..Default::default() };
        let plain = Modifiers::default();
        assert_eq!(queue.push_dom_key("MetaLeft", true, false, meta), None);
        queue.update_canvas_focus(true, 1);
        assert_eq!(queue.push_dom_key("MetaLeft", false, false, plain), None);
        assert_eq!(queue.push_dom_key("MetaRight", true, false, meta), None);
        assert_eq!(queue.push_dom_key("MetaRight", true, true, meta), None);
        assert_eq!(queue.push_dom_key("MetaRight", false, false, plain), None);
        let mut entries = queue.take(viewport());
        assert!(matches!(entries.pop_front(), Some(QueuedInput::FocusGained)));
        for expected in [plain, meta, plain] {
            assert!(matches!(entries.pop_front(), Some(QueuedInput::Modifiers(actual)) if actual == expected));
        }
        assert!(entries.is_empty());
    }

    #[test]
    fn click_after_focus_keeps_its_modifiers_until_the_physical_release() {
        let mut queue = PointerQueue::default();
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        let plain = Modifiers::default();
        queue.push_key(KeyCode::ControlLeft, true, false, ctrl);
        queue.update_canvas_focus(true, 1);
        assert!(queue.push(DomPointerSample { modifiers: ctrl, ..pointer("mouse", 1, Down) }));
        queue.push_key(KeyCode::ControlLeft, false, false, plain);
        assert!(!queue.push(pointer("mouse", 1, Up)));
        queue.push_key(KeyCode::A, true, false, plain);

        let mut entries = queue.take(viewport());
        assert!(matches!(entries.pop_front(), Some(QueuedInput::FocusGained)));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, modifiers)) if sample.action == PointerAction::Press(MouseButton::Left) && modifiers == ctrl));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Modifiers(modifiers)) if modifiers == plain));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, modifiers)) if sample.action == PointerAction::Release(MouseButton::Left) && modifiers == plain));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Key { key: KeyCode::A, pressed: true, modifiers }) if modifiers == plain));
        assert!(entries.is_empty());
    }

    #[test]
    fn mouse_chord_tracks_its_three_buttons_and_only_cancels_held_buttons() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        let mouse = |phase, button, buttons| DomPointerSample { button, buttons, ..pointer("mouse", 1, phase) };
        assert!(queue.push(mouse(Down, 0, 1)));
        assert!(!queue.push(mouse(Move, 2, 3)));
        assert!(!queue.push(mouse(Move, 1, 7)));
        assert!(!queue.push(mouse(Move, -1, 7)));
        assert!(!queue.push(mouse(Move, 2, 5)));
        assert!(!queue.push(DomPointerSample { lost_capture: true, ..mouse(Cancel, -1, 0) }));
        let mut entries = queue.take(viewport());
        for action in [PointerAction::Press(MouseButton::Left), PointerAction::Press(MouseButton::Right),
            PointerAction::Press(MouseButton::Middle), PointerAction::Move, PointerAction::Release(MouseButton::Right)] {
            assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, _)) if sample.action == action));
        }
        let Some(QueuedInput::MouseCancelled(sample, _, held)) = entries.pop_front() else { panic!("missing mouse cancellation") };
        assert_eq!(sample.action, PointerAction::Cancel);
        assert_eq!(mouse_neutral_edges(held).collect::<Vec<_>>(),
            [InputEdge::Mouse { button: MouseButton::Left, pressed: false }, InputEdge::Mouse { button: MouseButton::Middle, pressed: false }]);
        assert!(entries.is_empty());
        assert!(queue.push(mouse(Down, 2, 2)));
        assert!(!queue.push(mouse(Up, 2, 0)));
        let mut entries = queue.take(viewport());
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, _)) if sample.action == PointerAction::Press(MouseButton::Right)));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, _)) if sample.action == PointerAction::Release(MouseButton::Right)));
        assert!(entries.is_empty());
    }

    #[test]
    fn mouse_side_buttons_emit_edges_alone_and_in_a_chord() {
        let mut queue = PointerQueue::default();
        queue.take(viewport());
        let mouse = |phase, button, buttons| DomPointerSample { button, buttons, ..pointer("mouse", 1, phase) };

        // An unsupported button must never create a held button or a release edge.
        assert!(!queue.push(mouse(Down, 5, 32)));
        assert!(!queue.push(mouse(Up, 5, 0)));
        assert!(queue.take(viewport()).is_empty());

        assert!(queue.push(mouse(Down, 4, 16)));
        assert!(!queue.push(mouse(Up, 4, 0)));
        assert!(queue.push(mouse(Down, 3, 8)));
        assert!(!queue.push(mouse(Move, 4, 24)));
        assert!(!queue.push(mouse(Move, 0, 25)));
        assert!(!queue.push(mouse(Move, 5, 57)));
        assert!(!queue.push(mouse(Move, 3, 49)));
        assert!(!queue.push(mouse(Move, 4, 33)));
        assert!(!queue.push(mouse(Move, 0, 32)));
        assert_eq!(queue.mouse_capture, None);
        assert!(!queue.push(mouse(Up, 5, 0)));

        let mut entries = queue.take(viewport());
        for action in [PointerAction::Press(MouseButton::Forward), PointerAction::Release(MouseButton::Forward),
            PointerAction::Press(MouseButton::Back), PointerAction::Press(MouseButton::Forward), PointerAction::Press(MouseButton::Left), PointerAction::Move,
            PointerAction::Release(MouseButton::Back), PointerAction::Release(MouseButton::Forward), PointerAction::Release(MouseButton::Left)] {
            assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _, _)) if sample.action == action));
        }
        assert!(entries.is_empty());
    }

    #[test]
    fn mouse_side_button_capture_loss_and_blur_release_only_held_buttons() {
        for blur in [false, true] {
            let mut queue = PointerQueue::default();
            queue.update_canvas_focus(true, 0);
            queue.take(viewport());
            let mouse = |phase, button, buttons| DomPointerSample { button, buttons, ..pointer("mouse", 1, phase) };
            assert!(queue.push(mouse(Down, 3, 8)));
            assert!(!queue.push(mouse(Move, 4, 24)));
            assert!(!queue.push(mouse(Move, 3, 16)));
            queue.take(viewport());

            let released = if blur {
                assert_eq!(queue.update_canvas_focus(false, 3), [1]);
                let Some(QueuedInput::FocusLost(contacts, released)) = queue.take(viewport()).pop_front() else { panic!("missing blur") };
                assert!(contacts.is_empty());
                released
            } else {
                assert!(!queue.push(DomPointerSample { lost_capture: true, ..mouse(Cancel, -1, 0) }));
                let Some(QueuedInput::MouseCancelled(sample, _, held)) = queue.take(viewport()).pop_front() else { panic!("missing mouse cancellation") };
                assert_eq!(sample.action, PointerAction::Cancel);
                mouse_neutral_edges(held).collect()
            };
            assert_eq!(released, [InputEdge::Mouse { button: MouseButton::Forward, pressed: false }]);
            assert_eq!(queue.mouse_capture, None);
            assert!(!queue.push(mouse(Up, 4, 0)));
            assert!(queue.take(viewport()).is_empty());
        }
    }

    #[test]
    fn wheel_mouse_left_and_mouse_cancelled_preserve_viewport_and_host_gating() {
        let mut queue = PointerQueue::default();
        let vp = viewport();
        queue.take(vp);
        let wheel = me_ui_bridge::CanvasWheelSample {
            pointer_id: MOUSE_POINTER_ID,
            position: [12.0, 24.0],
            delta: me_ui_bridge::CanvasWheelDelta::Lines([0.0, 1.0]),
            shift: false,
            time: 5,
        };
        queue.push_wheel(wheel);
        queue.mouse_left();
        assert!(queue.push(pointer("mouse", 1, Down)));
        assert!(!queue.push(DomPointerSample { lost_capture: true, ..pointer("mouse", 1, Cancel) }));
        let mut entries = queue.take(vp);
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Wheel(sample, event_vp)) if sample.time == 5 && event_vp == vp));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::MouseLeft)));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, event_vp, _)) if sample.action == PointerAction::Press(MouseButton::Left) && event_vp == vp));
        assert!(matches!(entries.pop_front(), Some(QueuedInput::MouseCancelled(sample, event_vp, held)) if sample.action == PointerAction::Cancel && event_vp == vp && held == 1));
        assert!(entries.is_empty());

        queue.update_host(Some(false), None, 6);
        queue.take(vp);
        queue.push_wheel(wheel);
        assert!(queue.take(vp).is_empty());
    }
}
