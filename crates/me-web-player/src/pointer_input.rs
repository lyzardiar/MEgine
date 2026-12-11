//! Browser pointer normalization shared by the DOM adapter and headless tests.

use std::collections::VecDeque;

use me_platform::MouseButton;
use me_ui_bridge::{CanvasPointerSample, CanvasTouchEvent, CanvasTouchInput, CanvasTouchKey, CanvasTouchPhase, CanvasViewport, MOUSE_POINTER_ID, PointerAction};

pub(crate) const WEB_VIEW: u64 = 1;
const WEB_WINDOW: u64 = 1;

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum ContactSource { Touch, Pen }

pub(crate) enum QueuedInput {
    Mouse(CanvasPointerSample, CanvasViewport),
    Contact(CanvasTouchEvent, CanvasViewport),
    FocusLost(Vec<CanvasTouchEvent>),
}

pub(crate) struct DomPointerSample<'a> {
    pub source: &'a str,
    pub raw_id: i32,
    pub phase: CanvasTouchPhase,
    pub position: Option<[f32; 2]>,
    pub time: u64,
    pub lost_capture: bool,
}

pub(crate) struct PointerQueue {
    pending: VecDeque<QueuedInput>,
    contacts: CanvasTouchInput<ContactSource>,
    viewport: CanvasViewport,
    mouse_capture: Option<i32>,
    focused: bool,
    visible: bool,
}

impl Default for PointerQueue {
    fn default() -> Self {
        Self { pending: VecDeque::new(), contacts: CanvasTouchInput::default(), viewport: CanvasViewport::from_target(0, 0, 1.0),
            mouse_capture: None, focused: true, visible: true }
    }
}

impl PointerQueue {
    pub(crate) fn update_host(&mut self, focused: Option<bool>, visible: Option<bool>, time: u64) -> Vec<i32> {
        let was_accepting = self.focused && self.visible;
        if let Some(focused) = focused { self.focused = focused; }
        if let Some(visible) = visible { self.visible = visible; }
        if !was_accepting || (self.focused && self.visible) { return Vec::new(); }
        let cancels = self.contacts.cancel_window(WEB_WINDOW, time);
        let captures = cancels.iter().map(|event| event.raw_id as i32).chain(self.mouse_capture.take()).collect();
        self.pending.push_back(QueuedInput::FocusLost(cancels));
        captures
    }

    pub(crate) fn push(&mut self, sample: DomPointerSample<'_>) -> bool {
        if !self.focused || !self.visible { return false; }
        let DomPointerSample { source, raw_id, phase, position, time, lost_capture } = sample;
        let viewport = self.viewport;
        match source {
            "mouse" => {
                if lost_capture && self.mouse_capture != Some(raw_id) { return false; }
                let action = match phase {
                    CanvasTouchPhase::Down => {
                        self.mouse_capture = Some(raw_id);
                        PointerAction::Press(MouseButton::Left)
                    }
                    CanvasTouchPhase::Move => PointerAction::Move,
                    CanvasTouchPhase::Up => {
                        if self.mouse_capture != Some(raw_id) { return false; }
                        self.mouse_capture = None;
                        PointerAction::Release(MouseButton::Left)
                    }
                    CanvasTouchPhase::Cancel => {
                        self.mouse_capture = None;
                        PointerAction::Cancel
                    }
                };
                self.pending.push_back(QueuedInput::Mouse(CanvasPointerSample { pointer_id: MOUSE_POINTER_ID, action, position, time }, viewport));
                phase == CanvasTouchPhase::Down
            }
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

    pub(crate) fn take(&mut self, viewport: CanvasViewport) -> VecDeque<QueuedInput> {
        self.viewport = viewport;
        std::mem::take(&mut self.pending)
    }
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
        DomPointerSample { source, raw_id, phase, position: Some([10.0, 20.0]), time: 2, lost_capture: false }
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
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, event_viewport)) if sample.pointer_id == MOUSE_POINTER_ID && event_viewport == viewport()));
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
        assert!(matches!(entries.pop_front(), Some(QueuedInput::Mouse(sample, _)) if sample.action == PointerAction::Press(MouseButton::Left)));
        let Some(QueuedInput::FocusLost(cancelled)) = entries.pop_front() else { panic!("missing blur") };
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
}
