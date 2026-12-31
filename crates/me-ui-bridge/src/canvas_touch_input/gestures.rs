use me_base::Vec2;
use me_script::{ScriptTouchGesture, ScriptTouchPhase};
use std::collections::BTreeMap;

const TAP_TRAVEL: f32 = 8.0;
const SWIPE_TRAVEL: f32 = 24.0;
const PAIR_MIN_SPAN: f32 = 4.0;

struct Finger {
    start: Vec2,
    point: Vec2,
    travel: f32,
    shared: bool,
}

#[derive(Default)]
pub(super) struct Gestures {
    fingers: BTreeMap<u64, Finger>,
    pub(super) events: Vec<ScriptTouchGesture>,
}

impl Gestures {
    pub(super) fn apply(&mut self, id: u64, phase: ScriptTouchPhase, position: [f32; 2]) {
        let point = Vec2::from_array(position);
        let before = self.pair();
        match phase {
            ScriptTouchPhase::Down => {
                let shared = !self.fingers.is_empty();
                for finger in self.fingers.values_mut() { finger.shared = true; }
                self.fingers.insert(id, Finger { start: point, point, travel: 0.0, shared });
            }
            ScriptTouchPhase::Move => {
                if let Some(finger) = self.fingers.get_mut(&id) {
                    finger.point = point;
                    finger.travel = finger.travel.max(finger.start.distance(point));
                }
            }
            ScriptTouchPhase::Up | ScriptTouchPhase::Cancel => {
                let Some(finger) = self.fingers.remove(&id) else { return; };
                if phase == ScriptTouchPhase::Cancel || finger.shared { return; }
                let delta = point - finger.start;
                if finger.travel.max(delta.length()) <= TAP_TRAVEL {
                    self.events.push(ScriptTouchGesture::Tap { id, position });
                } else if delta.length() >= SWIPE_TRAVEL {
                    self.events.push(ScriptTouchGesture::Swipe { id, delta: delta.to_array() });
                }
            }
        }
        if phase == ScriptTouchPhase::Move
            && let (Some((ids, old, old_center)), Some((_, new, center))) = (before, self.pair())
            && old.length().min(new.length()) >= PAIR_MIN_SPAN && (old != new || old_center != center)
        {
            let angle = (old.x * new.y - old.y * new.x).atan2(old.dot(new));
            self.events.push(ScriptTouchGesture::Transform { ids, center: center.to_array(), scale: new.length() / old.length(), rotation: angle });
        }
    }

    fn pair(&self) -> Option<([u64; 2], Vec2, Vec2)> {
        if self.fingers.len() != 2 { return None; }
        let mut fingers = self.fingers.iter();
        let ((&a, first), (&b, second)) = (fingers.next()?, fingers.next()?);
        Some(([a, b], second.point - first.point, first.point.midpoint(second.point)))
    }
}
