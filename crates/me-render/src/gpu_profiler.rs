//! Shared, host-numbered asynchronous GPU profiler for Editor and Player.

mod history;
mod sink;
mod slot_trace;
#[cfg(test)]
mod tests;

pub use history::*;
pub use sink::LiveGpuTimingSink;
pub use slot_trace::GpuSlotTrace;
use slot_trace::{ReadbackObservation, ReclaimOutcome, SlotEvent};
pub use crate::gpu_profiler_stats::{GpuFrameReport, GpuWindowStats};
#[cfg(feature = "editor-gizmos")]
use crate::frame_debugger::TimestampUnavailable;
#[cfg(not(feature = "editor-gizmos"))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimestampUnavailable {
    AdapterFeatureMissing,
    DisabledByFlag,
}
use crate::gpu_profiler_stats::{pass_ms, summarize_gpu_frame};
use me_gpu::{GpuDevice, GpuTimestampRing, GpuTimestampRingCounters, LIVE_RING_SLOTS, RawGpuTimestamps, wgpu};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LiveGpuTimingMode {
    Hardware { timestamp_period_ns: f32, supports_compute_timestamps: bool },
    Unsupported { reason: TimestampUnavailable },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuFrameDisposition { Draw, NoTargetDraw, FrameDebuggerCapture, FrozenReplay }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GpuProfilerCounters {
    pub io: GpuTimestampRingCounters,
    pub completed_gpu_frames: u64,
    pub late_discarded_frames: u64,
    pub dropped_slot_exhausted_frames: u64,
    pub truncated_pass_frames: u64,
    pub aborted_readback_frames: u64,
    pub anomalous_counter_frames: u64,
}

#[derive(Clone, Copy)]
struct Reservation {
    identity: GpuFrameIdentity,
    id: u64,
    period_ns: f32,
}

trait Readbacks {
    fn poll(&mut self) -> bool;
    fn take(&mut self, index: usize) -> Option<Result<RawGpuTimestamps, ()>>;
    fn cancel(&mut self, index: usize);
}

struct HardwareReadbacks<'a> { ring: &'a mut GpuTimestampRing, gpu: &'a GpuDevice }

impl Readbacks for HardwareReadbacks<'_> {
    fn poll(&mut self) -> bool { self.gpu.device.poll(wgpu::PollType::Poll).is_ok() }
    fn take(&mut self, index: usize) -> Option<Result<RawGpuTimestamps, ()>> { self.ring.try_take(index) }
    fn cancel(&mut self, index: usize) { self.ring.cancel(index); }
}

#[derive(Default)]
struct Session {
    history: Option<History>,
    in_flight: [Option<Reservation>; LIVE_RING_SLOTS],
    reservation_id: u64,
    recording: bool,
    grace: u8,
    epoch: u64,
    target: TargetViewport,
    latest: Option<u64>,
    last_poll: Option<u64>,
    counters: GpuProfilerCounters,
    slot_trace: Option<GpuSlotTrace>,
}

impl Session {
    #[inline]
    fn trace_slot_event(&mut self, host_frame: Option<u64>, event: SlotEvent) {
        if let Some(trace) = &mut self.slot_trace {
            trace.record(host_frame, self.counters.io.polls, &self.in_flight, event);
        }
    }

    fn set_recording(&mut self, recording: bool) {
        if self.recording != recording {
            self.recording = recording;
            self.grace = if recording { 0 } else { 3 };
        }
    }

    fn clear(&mut self) {
        self.epoch = self.epoch.wrapping_add(1);
        self.latest = None;
        if let Some(history) = &mut self.history { history.clear(); }
    }

    fn set_target(&mut self, target: TargetViewport) {
        if self.target != target {
            self.clear();
            self.target = target;
        }
    }

    fn push_frame(&mut self, frame_no: u64, generation: u64, state: FrameGpuState) -> Option<GpuFrameIdentity> {
        let identity = GpuFrameIdentity { frame_no, device_generation: generation, session_epoch: self.epoch, target: self.target };
        self.history.get_or_insert_with(History::new).push(identity, state)?;
        Some(identity)
    }

    fn reserve(&mut self, frame_no: u64, generation: u64, period_ns: f32) -> Option<(usize, Reservation)> {
        self.trace_slot_event(Some(frame_no), SlotEvent::BeforeAcquire);
        let index = self.in_flight.iter().position(Option::is_none);
        let state = if index.is_some() { FrameGpuState::Pending } else { FrameGpuState::Dropped(GpuDropReason::SlotExhausted) };
        let Some(identity) = self.push_frame(frame_no, generation, state) else {
            self.trace_slot_event(Some(frame_no), SlotEvent::AcquireSkipped);
            return None;
        };
        let Some(index) = index else {
            self.counters.dropped_slot_exhausted_frames += 1;
            self.trace_slot_event(Some(frame_no), SlotEvent::SlotExhausted);
            return None;
        };
        self.reservation_id = self.reservation_id.wrapping_add(1);
        let reservation = Reservation { identity, id: self.reservation_id, period_ns };
        self.in_flight[index] = Some(reservation);
        self.trace_slot_event(Some(frame_no), SlotEvent::Acquired { slot: index, reservation_id: reservation.id });
        Some((index, reservation))
    }

    fn settle(&mut self, index: usize, result: Result<&[[u64; 2]], ()>, host_frame: Option<u64>) {
        let Some(request) = self.in_flight[index].take() else { return; };
        let identity = request.identity;
        let row = self.history.as_mut().and_then(|history| history.frame_mut(identity.frame_no));
        let Some(row) = row.filter(|row| row.identity == identity && identity.session_epoch == self.epoch
            && row.gpu_state == FrameGpuState::Pending) else {
            self.counters.late_discarded_frames += 1;
            self.trace_slot_event(host_frame, SlotEvent::Reclaimed { slot: index, reservation_id: request.id, outcome: ReclaimOutcome::Discarded });
            return;
        };
        let pass_count = row.passes.len() as u32;
        let expected = row.passes.iter().filter(|pass| pass.timing == GpuPassTiming::Pending).count();
        let result = result.ok().filter(|pairs| pairs.len() == expected);
        if pass_count > me_gpu::MAX_TIMESTAMP_PASSES {
            self.counters.truncated_pass_frames += 1;
            if self.counters.truncated_pass_frames == 1 { tracing::warn!("live GPU profiler truncated after 128 passes"); }
        }
        row.gpu_state = match result.map(|pairs| summarize_gpu_frame(pairs, request.period_ns, pass_count)) {
            Some(Ok(report)) => {
                for (pass, &[start_tick, end_tick]) in row.passes.iter_mut().filter(|pass| pass.timing == GpuPassTiming::Pending).zip(result.unwrap()) {
                    let gpu_ms = pass_ms([start_tick, end_tick], request.period_ns).expect("frame deltas already validated");
                    pass.timing = GpuPassTiming::Measured { start_tick, end_tick, gpu_ms };
                }
                self.latest = self.latest.max(Some(identity.frame_no));
                self.counters.completed_gpu_frames += 1;
                FrameGpuState::Ready(report)
            }
            Some(Err(_)) => {
                self.counters.anomalous_counter_frames += 1;
                if self.counters.anomalous_counter_frames == 1 { tracing::warn!("live GPU profiler discarded an anomalous timestamp frame"); }
                FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta)
            }
            None => {
                self.counters.aborted_readback_frames += 1;
                FrameGpuState::Dropped(GpuDropReason::ReadbackAborted)
            }
        };
        for pass in &mut row.passes {
            if pass.timing == GpuPassTiming::Pending { pass.timing = GpuPassTiming::Unavailable; }
        }
        if self.slot_trace.is_some() {
            let outcome = match row.gpu_state {
                FrameGpuState::Ready(_) => ReclaimOutcome::Ready,
                FrameGpuState::Dropped(GpuDropReason::AnomalousCounterDelta) => ReclaimOutcome::AnomalousCounterDelta,
                _ => ReclaimOutcome::ReadbackAborted,
            };
            self.trace_slot_event(host_frame, SlotEvent::Reclaimed { slot: index, reservation_id: request.id, outcome });
        }
        if let Some(history) = &mut self.history { history.mark_dirty(); }
    }

    fn abort(&mut self, backend: &mut impl Readbacks, host_frame: Option<u64>) {
        for index in 0..LIVE_RING_SLOTS {
            if self.in_flight[index].is_some() {
                backend.cancel(index);
                self.settle(index, Err(()), host_frame);
            }
        }
    }

    fn harvest(&mut self, host_frame: u64, backend: &mut impl Readbacks) -> bool {
        if self.in_flight.iter().all(Option::is_none) || self.last_poll.is_some_and(|last| last >= host_frame) { return true; }
        let frame = Some(host_frame);
        self.last_poll = frame;
        self.trace_slot_event(frame, SlotEvent::BeforePoll);
        self.counters.io.polls += 1;
        let succeeded = backend.poll();
        self.trace_slot_event(frame, SlotEvent::AfterPoll { succeeded });
        if !succeeded {
            self.abort(backend, frame);
            return false;
        }
        let mut readbacks = self.slot_trace.as_ref().map(|_| [ReadbackObservation::Unchecked; LIVE_RING_SLOTS]);
        for index in 0..LIVE_RING_SLOTS {
            if self.in_flight[index].is_none() { continue; }
            let result = backend.take(index);
            if let Some(readbacks) = &mut readbacks {
                readbacks[index] = match result.as_ref() {
                    Some(Ok(_)) => ReadbackObservation::Read,
                    Some(Err(())) => ReadbackObservation::Failed,
                    None => ReadbackObservation::NotReady,
                };
            }
            if let Some(result) = result {
                self.settle(index, result.as_ref().map(RawGpuTimestamps::as_slice).map_err(|_| ()), frame);
            }
        }
        if !self.recording {
            self.grace = self.grace.saturating_sub(1);
            if self.grace == 0 { self.abort(backend, frame); }
        }
        if let Some(readbacks) = readbacks { self.trace_slot_event(frame, SlotEvent::AfterHarvest { readbacks }); }
        true
    }
}

/// Record one actual render target per host tick. CPU sampling is owned by the host.
#[derive(Default)]
pub struct LiveGpuProfiler {
    session: Session,
    ring: Option<GpuTimestampRing>,
    device_generation: Option<u64>,
    device_failed: bool,
    mode: Option<LiveGpuTimingMode>,
    compute_supported: Option<bool>,
    overhead: Option<Duration>,
    overhead_frame: Option<u64>,
}

impl LiveGpuProfiler {
    pub fn new() -> Self { Self::default() }
    pub fn set_recording(&mut self, recording: bool) { self.session.set_recording(recording); }
    pub fn is_recording(&self) -> bool { self.session.recording }
    pub fn clear(&mut self) { self.session.clear(); }
    pub fn epoch(&self) -> u64 { self.session.epoch }
    pub fn target(&self) -> TargetViewport { self.session.target }
    pub fn set_target(&mut self, target: TargetViewport) { self.session.set_target(target); }
    /// Select the next target in a continuous Editor recording. Each row and
    /// in-flight readback retains the target of its original submission.
    pub fn set_target_preserving_history(&mut self, target: TargetViewport) { self.session.target = target; }
    pub fn timing_mode(&self) -> Option<LiveGpuTimingMode> { self.mode }
    pub fn counters(&self) -> GpuProfilerCounters { self.session.counters }
    pub fn latest_completed_frame(&self) -> Option<u64> {
        self.session.latest.filter(|&frame| self.frame(frame).is_some())
    }
    pub fn frame(&self, frame_no: u64) -> Option<&ProfilerFrameSample> { self.session.history.as_ref()?.frame(frame_no) }
    pub fn frames(&self) -> impl DoubleEndedIterator<Item = &ProfilerFrameSample> {
        self.session.history.iter().flat_map(History::frames)
    }
    /// Pass labels aggregate all occurrences of the same label in each ready frame.
    pub fn window_stats(&self, label: Option<&str>) -> GpuWindowStats {
        self.session.history.as_ref().map_or_else(GpuWindowStats::default, |history| history.window(label))
    }
    pub fn window_stats_for_prefix(&self, prefix: &str) -> GpuWindowStats {
        self.session.history.as_ref().map_or_else(GpuWindowStats::default, |history| history.window_matching(Some(prefix), true))
    }

    pub fn in_flight_count(&self) -> usize { self.session.in_flight.iter().flatten().count() }
    pub fn has_gpu_pool(&self) -> bool { self.ring.is_some() }

    /// Enable bounded host observations before the first reservation.
    pub fn enable_slot_trace(&mut self, host_frames: usize) {
        assert_eq!(self.in_flight_count(), 0, "enable slot diagnostics before acquiring a slot");
        self.session.slot_trace = Some(GpuSlotTrace::new(host_frames));
    }

    pub fn take_slot_trace(&mut self) -> Option<GpuSlotTrace> { self.session.slot_trace.take() }

    /// Opt-in benchmark timing, independent of the GPU timestamp domain.
    pub fn set_measure_cpu_overhead(&mut self, enabled: bool) { self.overhead = enabled.then_some(Duration::ZERO); }
    pub fn cpu_overhead_us(&self) -> Option<f64> { self.overhead.map(|elapsed| elapsed.as_secs_f64() * 1_000_000.0) }
    pub fn measure_window_stats(&mut self, label: Option<&str>) -> GpuWindowStats {
        let started = self.overhead_started();
        let result = self.session.history.as_mut().map_or_else(GpuWindowStats::default, |history| history.window_cached_mut(label));
        self.add_overhead(started);
        result
    }

    fn overhead_started(&self) -> Option<Instant> { self.overhead.is_some().then(Instant::now) }
    fn add_overhead(&mut self, started: Option<Instant>) {
        if let (Some(started), Some(elapsed)) = (started, &mut self.overhead) { *elapsed += started.elapsed(); }
    }

    /// Used for backends with a separate Compute restriction and for capability injection.
    /// WGPU's base timestamp feature covers descriptor timestamp writes in both pass types.
    pub fn set_compute_timestamps_supported(&mut self, supported: bool) { self.compute_supported = Some(supported); }

    fn sync_device(&mut self, gpu: &GpuDevice, generation: u64, host_frame: u64) {
        if self.device_generation != Some(generation) {
            if self.device_generation.is_some() {
                self.session.clear();
                self.abort(gpu, Some(host_frame));
            }
            self.device_generation = Some(generation);
            self.device_failed = false;
        }
        self.mode = Some(if gpu.caps.timestamp_query_disabled_by_config {
            LiveGpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag }
        } else if self.device_failed || !gpu.caps.supports_timestamp_query {
            LiveGpuTimingMode::Unsupported { reason: TimestampUnavailable::AdapterFeatureMissing }
        } else {
            LiveGpuTimingMode::Hardware { timestamp_period_ns: gpu.queue.get_timestamp_period(),
                supports_compute_timestamps: self.compute_supported.unwrap_or(gpu.device.limits().max_compute_workgroups_per_dimension != 0) }
        });
    }

    fn abort(&mut self, gpu: &GpuDevice, host_frame: Option<u64>) {
        if let Some(mut ring) = self.ring.take() {
            self.session.abort(&mut HardwareReadbacks { gpu, ring: &mut ring }, host_frame);
        }
    }

    /// Stops recording, settles outstanding requests immediately and frees the timestamp pool.
    pub fn close(&mut self, gpu: &GpuDevice) {
        self.set_recording(false);
        self.abort(gpu, None);
    }

    /// Call once per host render tick, including when paused/frozen or the target did not draw.
    pub fn tick(&mut self, gpu: &GpuDevice, host_frame: u64, device_generation: u64) {
        if self.overhead.is_some() && self.overhead_frame != Some(host_frame) {
            self.overhead_frame = Some(host_frame);
            self.overhead = Some(Duration::ZERO);
        }
        let started = self.overhead_started();
        self.sync_device(gpu, device_generation, host_frame);
        if let Some(ring) = &mut self.ring
            && !self.session.harvest(host_frame, &mut HardwareReadbacks { gpu, ring }) {
            self.ring = None;
            self.device_failed = true;
            self.sync_device(gpu, device_generation, host_frame);
        }
        self.add_overhead(started);
    }

    /// Tick before acquiring. Pass the effective viewport after any Game-to-Scene fallback.
    /// Submit every timed encoder in order and call the sink's finish after the final submit.
    pub fn begin_frame<'a>(&'a mut self, gpu: &GpuDevice, host_frame: u64, device_generation: u64,
        target: TargetViewport, disposition: GpuFrameDisposition,
    ) -> Option<LiveGpuTimingSink<'a>> {
        let capture = self.reserve_frame(gpu, host_frame, device_generation, target, disposition)?;
        Some(LiveGpuTimingSink::new(self, capture))
    }

    /// Defer a Player draw reservation until render preparation reaches the first
    /// Pass or graph report. No poll or QuerySet reservation precedes that work.
    pub fn begin_prepared_draw<'a>(&'a mut self, gpu: &'a GpuDevice, host_frame: u64, device_generation: u64,
        target: TargetViewport,
    ) -> Option<LiveGpuTimingSink<'a>> {
        if !self.session.recording || gpu.caps.timestamp_query_disabled_by_config || !gpu.caps.supports_timestamp_query {
            return self.begin_frame(gpu, host_frame, device_generation, target, GpuFrameDisposition::Draw);
        }
        Some(LiveGpuTimingSink::deferred(self, gpu, host_frame, device_generation, target))
    }

    fn reserve_frame(&mut self, gpu: &GpuDevice, host_frame: u64, device_generation: u64,
        target: TargetViewport, disposition: GpuFrameDisposition,
    ) -> Option<sink::Capture> {
        self.set_target(target);
        self.tick(gpu, host_frame, device_generation);
        let started = self.overhead_started();
        let Some(LiveGpuTimingMode::Hardware { timestamp_period_ns, supports_compute_timestamps }) = self.mode else { return None; };
        if !self.session.recording { return None; }
        let reason = match disposition {
            GpuFrameDisposition::Draw => None,
            GpuFrameDisposition::NoTargetDraw => Some(GpuNotSampled::NoTargetDraw),
            GpuFrameDisposition::FrameDebuggerCapture => Some(GpuNotSampled::FrameDebuggerCapture),
            GpuFrameDisposition::FrozenReplay => return None,
        };
        if let Some(reason) = reason {
            self.session.push_frame(host_frame, device_generation, FrameGpuState::NotSampled(reason));
            return None;
        }
        if self.ring.is_none() {
            self.ring = GpuTimestampRing::new(gpu);
            self.ring.as_ref()?;
            self.session.counters.io.query_sets_created += LIVE_RING_SLOTS as u64;
            self.session.counters.io.buffers_created += LIVE_RING_SLOTS as u64 + 1;
        }
        let reservation = self.session.reserve(host_frame, device_generation, timestamp_period_ns);
        self.add_overhead(started);
        let (slot, reservation) = reservation?;
        Some(sink::Capture { slot, request: reservation, compute: supports_compute_timestamps })
    }
}
