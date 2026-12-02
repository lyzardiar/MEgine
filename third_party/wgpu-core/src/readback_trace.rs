//! Opt-in native readback events. Submission indices and fence watermarks are device-local.

use alloc::{sync::Arc, vec::Vec};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::{sync::{Mutex, OnceLock}, time::Instant};

static ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Monotonic process time shared with host slot events.
pub fn readback_trace_time_ns() -> u64 {
    ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadbackEventKind {
    QueueSubmitStart,
    QueueSubmitEnd,
    Submitted,
    Fence,
    Registered { wait_for: u64 },
    SignalPublished { success: bool },
    Retired,
}

#[derive(Clone, Copy, Debug)]
pub struct ReadbackEvent {
    pub time_ns: u64,
    pub kind: ReadbackEventKind,
    pub buffer_id: u64,
    pub reservation: u64,
    pub submission: u64,
    pub fence: u64,
}

/// Preallocated recording storage shared by all tagged buffers on one device.
#[derive(Debug)]
pub struct ReadbackTrace {
    events: Mutex<Vec<ReadbackEvent>>,
    next_buffer: AtomicU64,
    fence: AtomicU64,
    dropped: AtomicU64,
    queue_tracking: AtomicBool,
}

impl ReadbackTrace {
    pub(crate) fn new(capacity: usize) -> Self {
        ORIGIN.get_or_init(Instant::now);
        Self {
            events: Mutex::new(Vec::with_capacity(capacity)),
            next_buffer: AtomicU64::new(1),
            fence: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
            queue_tracking: AtomicBool::new(false),
        }
    }

    pub fn enable_queue_tracking(&self) {
        self.queue_tracking.store(true, Ordering::Release);
    }

    pub(crate) fn queue_submit(&self, kind: ReadbackEventKind, submission: u64) {
        if self.queue_tracking.load(Ordering::Acquire) {
            self.record(kind, 0, 0, submission, self.fence.load(Ordering::Acquire));
        }
    }

    pub(crate) fn observe_fence(&self, fence: u64) {
        self.fence.fetch_max(fence, Ordering::AcqRel);
        self.record(ReadbackEventKind::Fence, 0, 0, 0, fence);
    }

    fn record(&self, kind: ReadbackEventKind, buffer_id: u64, reservation: u64, submission: u64, fence: u64) {
        let time_ns = readback_trace_time_ns();
        if let Ok(mut events) = self.events.try_lock() {
            if events.len() < events.capacity() {
                events.push(ReadbackEvent { time_ns, kind, buffer_id, reservation, submission, fence });
                return;
            }
        }
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// Copy the recorded evidence outside the measured workload.
    pub fn snapshot(&self) -> (Vec<ReadbackEvent>, u64) {
        let mut events = self.events.lock().unwrap().clone();
        events.sort_by_key(|event| event.time_ns);
        (events, self.dropped.load(Ordering::Acquire))
    }
}

#[derive(Debug)]
pub struct ReadbackTraceBuffer {
    trace: Arc<ReadbackTrace>,
    id: u64,
    submission: AtomicU64,
}

impl ReadbackTraceBuffer {
    pub(crate) fn new(trace: Arc<ReadbackTrace>) -> Self {
        let id = trace.next_buffer.fetch_add(1, Ordering::Relaxed);
        Self { trace, id, submission: AtomicU64::new(0) }
    }

    pub fn trace(&self) -> &Arc<ReadbackTrace> { &self.trace }

    pub(crate) fn submitted(&self, index: u64) {
        if self.submission.swap(index, Ordering::AcqRel) != index {
            self.record(ReadbackEventKind::Submitted, 0, index);
        }
    }

    pub fn request(self: &Arc<Self>, reservation: u64) -> ReadbackTraceRequest {
        ReadbackTraceRequest { buffer: self.clone(), reservation }
    }

    pub fn retired(&self, reservation: u64) {
        self.record(ReadbackEventKind::Retired, reservation, 0);
    }

    fn record(&self, kind: ReadbackEventKind, reservation: u64, submission: u64) {
        self.trace.record(kind, self.id, reservation, submission, self.trace.fence.load(Ordering::Acquire));
    }
}

#[derive(Clone)]
pub struct ReadbackTraceRequest {
    buffer: Arc<ReadbackTraceBuffer>,
    reservation: u64,
}

impl ReadbackTraceRequest {
    pub(crate) fn registered(&self, wait_for: u64) {
        self.buffer.record(ReadbackEventKind::Registered { wait_for }, self.reservation, self.buffer.submission.load(Ordering::Acquire));
    }

    pub(crate) fn published(&self, success: bool) {
        self.buffer.record(ReadbackEventKind::SignalPublished { success }, self.reservation, 0);
    }
}
