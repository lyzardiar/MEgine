/// A frame-wide inclusive draw limit. The event that reaches the limit is still encoded.
#[derive(Default)]
pub struct DrawTruncateCursor {
    next: u32,
    through: Option<u32>,
}

impl DrawTruncateCursor {
    pub fn through(event_id: u32) -> Self { Self { next: 0, through: Some(event_id) } }
    pub fn next_event(&self) -> u32 { self.next }
    pub fn stopped(&self) -> bool { self.through.is_some_and(|last| self.next > last) }

    /// Advance only after a real clear or draw has been encoded.
    pub fn record(&mut self) -> Option<u32> {
        if self.stopped() { return None; }
        let event = self.next;
        self.next = event.checked_add(1).expect("draw event index overflow");
        Some(event)
    }
}

/// Debug information for one actual ordered quad or projected-triangle draw.
pub struct OrderedDrawInfo {
    pub vertices: std::ops::Range<u32>,
    pub instances: std::ops::Range<u32>,
    pub texture_page: usize,
    /// Solid, sprite, glyph, and missing sprite source quads, in that order.
    pub quads_by_kind: [u32; 4],
    pub cpu_encode_us: f64,
}

pub trait OrderedDrawObserver {
    fn draw(&mut self, draw: OrderedDrawInfo) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclusive_cursor_can_stop_at_first_and_last_events() {
        for limit in [0, 3] {
            let mut cursor = DrawTruncateCursor::through(limit);
            for event in 0..=limit {
                assert!(!cursor.stopped());
                assert_eq!(cursor.record(), Some(event));
            }
            assert!(cursor.stopped());
            assert_eq!(cursor.record(), None);
            assert_eq!(cursor.next_event(), limit + 1);
        }
    }
}
