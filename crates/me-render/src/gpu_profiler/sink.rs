use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugPass, FrameDebug3d, FrameDebugFeatures};
use me_gpu::{MAX_TIMESTAMP_PASSES, graph::GraphNodeId};

#[derive(Clone, Copy)]
pub(super) struct Capture {
    pub(super) slot: usize,
    pub(super) request: Reservation,
    pub(super) compute: bool,
}

struct DeferredDraw<'a> {
    gpu: &'a GpuDevice,
    host_frame: u64,
    device_generation: u64,
    target: TargetViewport,
}

/// Pass-only observer. One instance spans all submissions of the selected viewport.
pub struct LiveGpuTimingSink<'a> {
    profiler: &'a mut LiveGpuProfiler,
    capture: Option<Capture>,
    deferred: Option<DeferredDraw<'a>>,
    submit_label: &'static str,
    timed: u32,
    resolved: u32,
    finished: bool,
}

impl<'a> LiveGpuTimingSink<'a> {
    pub(super) fn new(profiler: &'a mut LiveGpuProfiler, capture: Capture) -> Self {
        Self { profiler, capture: Some(capture), deferred: None, submit_label: "", timed: 0, resolved: 0, finished: false }
    }

    pub(super) fn deferred(profiler: &'a mut LiveGpuProfiler, gpu: &'a GpuDevice, host_frame: u64,
        device_generation: u64, target: TargetViewport,
    ) -> Self {
        Self { profiler, capture: None, deferred: Some(DeferredDraw { gpu, host_frame, device_generation, target }),
            submit_label: "", timed: 0, resolved: 0, finished: false }
    }

    fn start(&mut self) -> Option<Capture> {
        if let Some(draw) = self.deferred.take() {
            self.capture = self.profiler.reserve_frame(draw.gpu, draw.host_frame, draw.device_generation, draw.target, GpuFrameDisposition::Draw);
        }
        self.capture
    }

    fn frame(&mut self, frame_no: u64) -> &mut ProfilerFrameSample {
        self.profiler.session.history.as_mut().unwrap().frame_mut(frame_no).unwrap()
    }

    fn pass(&mut self, label: &str, node: Option<GraphNodeId>, compute: bool) -> Option<u32> {
        let capture = self.start()?;
        let started = self.profiler.overhead_started();
        let submit_label = self.submit_label;
        let supported = !compute || capture.compute;
        let frame = self.frame(capture.request.identity.frame_no);
        let pass_index = frame.passes.len() as u32;
        let timing = if pass_index >= MAX_TIMESTAMP_PASSES { GpuPassTiming::Truncated }
            else if !supported { GpuPassTiming::UnsupportedOnBackend } else { GpuPassTiming::Pending };
        frame.passes.push(GpuPassSample { pass_index, label: GpuPassLabel::new(label), submit_label,
            graph_node: node, category: GpuPassCategory::of(label, compute), timing });
        self.profiler.add_overhead(started);
        if timing != GpuPassTiming::Pending { return None; }
        let index = self.timed;
        self.timed += 1;
        self.profiler.session.counters.io.query_writes_encoded += 2;
        Some(index)
    }

    /// Finalize only after the last measured command buffer has been submitted.
    pub fn finish(mut self, _gpu: &GpuDevice) {
        self.finished = true;
        let Some(capture) = self.start() else { return; };
        let started = self.profiler.overhead_started();
        let host_frame = Some(capture.request.identity.frame_no);
        if self.timed == 0 {
            self.profiler.session.settle(capture.slot, Ok(&[]), host_frame);
        } else if self.resolved == self.timed {
            self.profiler.ring.as_mut().unwrap().request_readback(capture.slot, capture.request.id, self.resolved);
            self.profiler.session.counters.io.maps_requested += 1;
            self.profiler.session.trace_slot_event(host_frame, SlotEvent::MapRequested { slot: capture.slot, reservation_id: capture.request.id });
        } else {
            self.profiler.session.settle(capture.slot, Err(()), host_frame);
        }
        self.profiler.add_overhead(started);
    }
}

impl Drop for LiveGpuTimingSink<'_> {
    fn drop(&mut self) {
        if !self.finished && let Some(capture) = self.capture {
            self.profiler.session.settle(capture.slot, Err(()), Some(capture.request.identity.frame_no));
        }
    }
}

impl FrameDebug3d for LiveGpuTimingSink<'_> {
    fn stopped(&self) -> bool { false }
    fn captures_draw_events(&self) -> bool { false }
    fn features(&self) -> FrameDebugFeatures { FrameDebugFeatures::CULLED_NODE_NAMES }
    fn graph_culled_node(&mut self, name: &str) {
        if let Some(capture) = self.start() { self.frame(capture.request.identity.frame_no).culled_nodes.push(GpuPassLabel::new(name)); }
    }
    fn graph_compiled(&mut self, culled_passes: usize) {
        if let Some(capture) = self.start() { self.frame(capture.request.identity.frame_no).culled_passes += culled_passes; }
    }
    fn begin_submit(&mut self, label: &'static str) { self.submit_label = label; }
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let index = self.pass(pass.label, pass.graph.map(|node| node.node_id), false)?;
        Some(self.profiler.ring.as_ref()?.render_writes(self.capture?.slot, index))
    }
    fn begin_compute_pass(&mut self, label: &str) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let index = self.pass(label, None, true)?;
        Some(self.profiler.ring.as_ref()?.compute_writes(self.capture?.slot, index))
    }
    fn event(&mut self, _: DebugEvent) {}
    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &DebugPass<'_>) {}
    fn end_submit(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let started = self.profiler.overhead_started();
        if self.timed > self.resolved {
            self.profiler.ring.as_ref().unwrap().resolve_and_copy(encoder, self.capture.unwrap().slot, self.resolved, self.timed);
            self.resolved = self.timed;
            self.profiler.session.counters.io.resolves_encoded += 1;
            self.profiler.session.counters.io.copies_encoded += 1;
        }
        self.profiler.add_overhead(started);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_profiler_prepared_draw_does_not_acquire_until_the_first_pass() {
        let gpu = GpuDevice::new_headless(Default::default()).unwrap();
        let Some(ring) = GpuTimestampRing::new(&gpu) else { return; };
        let mut profiler = LiveGpuProfiler::new();
        profiler.set_recording(true);
        profiler.set_target(TargetViewport::Player);
        profiler.tick(&gpu, 0, 1);
        profiler.ring = Some(ring);
        // None of these reservations has a completed mapping when the draw reaches the first Pass.
        let slots = LIVE_RING_SLOTS as u64;
        for frame in 1..=slots { profiler.session.reserve(frame, 1, 1.0).unwrap(); }

        let mut sink = profiler.begin_prepared_draw(&gpu, slots + 1, 1, TargetViewport::Player).unwrap();
        sink.begin_submit("prepared-player-frame");
        assert!(sink.profiler.frame(slots + 1).is_none());
        assert_eq!(sink.profiler.counters().io.polls, 0);
        assert!(sink.begin_compute_pass("compute").is_none());
        assert!(sink.begin_compute_pass("later_compute").is_none());
        sink.finish(&gpu);

        assert_eq!(profiler.frame(slots + 1).unwrap().gpu_state, FrameGpuState::Dropped(GpuDropReason::SlotExhausted));
        let counters = profiler.counters();
        assert_eq!(counters.dropped_slot_exhausted_frames, 1);
        assert_eq!((counters.io.polls, counters.io.waits, counters.io.query_writes_encoded), (1, 0, 0));
    }
}
