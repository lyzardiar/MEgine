//! Pure event index collection for a sorted clip and an unwrapped fixed-step clock.

use super::{AnimationEventMarker2D, ClipTiming2D, MAX_EVENTS_PER_STEP_PER_PLAYER, WrapMode2D};
use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClipEventCursor2D {
    pub swept_raw_tick: f64,
    pub head_dispatched: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ClipEventSweep2D {
    pub event_indices: Vec<usize>,
    pub truncated: bool,
}

impl ClipEventSweep2D {
    fn append(&mut self, range: Range<usize>, budget: usize) {
        let count = (budget - self.event_indices.len()).min(range.len());
        self.event_indices.extend(range.start..range.start + count);
        self.truncated = count < range.len();
    }
}

pub(super) fn snap_raw_tick(tick: f64) -> f64 {
    let nearest = tick.round();
    if (tick - nearest).abs() <= 1e-8 { nearest } else { tick }
}

/// Poll F0 when the caller is active, playing and has positive effective speed.
/// Repeated calls are inert until the caller resets the cursor for a new state or replay.
pub fn sweep_initial_head_2d(events: &[AnimationEventMarker2D], cursor: &mut ClipEventCursor2D, budget: usize) -> ClipEventSweep2D {
    let mut result = ClipEventSweep2D::default();
    if cursor.head_dispatched { return result; }
    cursor.head_dispatched = true;
    cursor.swept_raw_tick = 0.0;
    let head = events.partition_point(|event| event.tick == 0);
    result.append(0..head, budget.min(MAX_EVENTS_PER_STEP_PER_PLAYER));
    result
}

/// Sweep the unwrapped interval from the cursor to the supplied endpoint, left-open and right-closed.
/// At an exact Loop boundary the tail precedes the next head. Disable terminal reentry for a source state exit.
/// Pass the remaining per-player budget across all sweeps of the same step. Truncation still consumes the interval.
pub fn sweep_interval_2d(events: &[AnimationEventMarker2D], timing: ClipTiming2D, cursor: &mut ClipEventCursor2D,
    curr_raw_tick: f64, allow_terminal_reentry: bool, budget: usize) -> ClipEventSweep2D {
    let mut result = ClipEventSweep2D::default();
    let previous = if cursor.swept_raw_tick.is_finite() { snap_raw_tick(cursor.swept_raw_tick.max(0.0)) } else { 0.0 };
    let next = if curr_raw_tick.is_finite() { snap_raw_tick(curr_raw_tick).max(previous) } else { previous };
    cursor.swept_raw_tick = next;
    if events.is_empty() || timing.duration_ticks == 0 || next <= previous { return result; }
    let duration = f64::from(timing.duration_ticks);
    let budget = budget.min(MAX_EVENTS_PER_STEP_PER_PLAYER);
    if timing.wrap_mode == WrapMode2D::Once {
        if previous < duration { result.append(interval(events, previous, next.min(duration)), budget); }
        return result;
    }

    let head = events.partition_point(|event| event.tick == 0);
    let end = events.partition_point(|event| event.tick <= timing.duration_ticks);
    if end == 0 { return result; }
    let body = &events[head..end];
    let elapsed = next - previous;
    // Relative cycle offsets stay small even if the absolute cycle number exceeds f64 integer precision.
    let mut local_start = previous.rem_euclid(duration);
    let mut cycle_start = -local_start;
    while cycle_start < elapsed {
        let tail = cycle_start + duration;
        let range = interval(body, local_start, (elapsed - cycle_start).min(duration));
        result.append(head + range.start..head + range.end, budget);
        if result.truncated { break; }
        if tail < elapsed || (tail == elapsed && allow_terminal_reentry) {
            result.append(0..head, budget);
        }
        if result.truncated || tail >= elapsed { break; }
        cycle_start = tail;
        local_start = 0.0;
    }
    result
}

fn interval(events: &[AnimationEventMarker2D], start: f64, end: f64) -> Range<usize> {
    events.partition_point(|event| f64::from(event.tick) <= start)
        ..events.partition_point(|event| f64::from(event.tick) <= end)
}
