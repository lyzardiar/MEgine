use super::Reservation;
use me_gpu::LIVE_RING_SLOTS;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum SlotPhase {
    Reserved,
    // The host requested mapping. Callback readiness is observed by the existing readback sweep.
    PendingMap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) struct OccupiedSlot {
    pub(super) reservation_id: u64,
    pub(super) frame_no: u64,
    device_generation: u64,
    session_epoch: u64,
    pub(super) phase: SlotPhase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) enum ReadbackObservation {
    #[default]
    Unchecked,
    NotReady,
    Read,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum ReclaimOutcome {
    Ready,
    ReadbackAborted,
    AnomalousCounterDelta,
    Discarded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
pub(super) enum SlotEvent {
    BeforePoll,
    AfterPoll { succeeded: bool },
    AfterHarvest { readbacks: [ReadbackObservation; LIVE_RING_SLOTS] },
    BeforeAcquire,
    Acquired { slot: usize, reservation_id: u64 },
    SlotExhausted,
    AcquireSkipped,
    MapRequested { slot: usize, reservation_id: u64 },
    Reclaimed { slot: usize, reservation_id: u64, outcome: ReclaimOutcome },
}

#[derive(Serialize)]
pub(super) struct SlotTraceEvent {
    pub(super) host_frame: Option<u64>,
    #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "64"))]
    time_ns: u64,
    poll_count: u64,
    pub(super) slots: [Option<OccupiedSlot>; LIVE_RING_SLOTS],
    #[serde(flatten)]
    pub(super) event: SlotEvent,
}

/// Opt-in host observations in event order. Array positions are physical slot indices.
/// GPU callback diagnostics can join on reservation_id without a second poll.
#[derive(Serialize)]
pub struct GpuSlotTrace {
    pub(super) events: Vec<SlotTraceEvent>,
    pub lost_events: u64,
    #[serde(skip)]
    map_requested: [bool; LIVE_RING_SLOTS],
}

impl GpuSlotTrace {
    const EVENTS_PER_HOST_FRAME: usize = 11;

    pub(super) fn new(host_frames: usize) -> Self {
        Self { events: Vec::with_capacity(host_frames * Self::EVENTS_PER_HOST_FRAME),
            lost_events: 0, map_requested: [false; LIVE_RING_SLOTS] }
    }

    /// Includes any drops during warmup as well as the measured window.
    pub fn slot_exhaustions(&self) -> u64 {
        self.events.iter().filter(|entry| entry.event == SlotEvent::SlotExhausted).count() as u64
    }

    pub(super) fn record(&mut self, host_frame: Option<u64>, poll_count: u64, requests: &[Option<Reservation>; LIVE_RING_SLOTS], event: SlotEvent) {
        match event {
            SlotEvent::Acquired { slot, .. } | SlotEvent::Reclaimed { slot, .. } => self.map_requested[slot] = false,
            SlotEvent::MapRequested { slot, .. } => self.map_requested[slot] = true,
            _ => {}
        }
        if self.events.len() == self.events.capacity() {
            self.lost_events += 1;
            return;
        }
        let slots = std::array::from_fn(|slot| requests[slot].map(|r| OccupiedSlot {
            reservation_id: r.id, frame_no: r.identity.frame_no,
            device_generation: r.identity.device_generation, session_epoch: r.identity.session_epoch,
            phase: if self.map_requested[slot] { SlotPhase::PendingMap } else { SlotPhase::Reserved },
        }));
        self.events.push(SlotTraceEvent {
            host_frame,
            #[cfg(all(not(target_arch = "wasm32"), target_has_atomic = "64"))]
            time_ns: me_gpu::wgpu::wgc::readback_trace::readback_trace_time_ns(),
            poll_count, slots, event,
        });
    }
}
