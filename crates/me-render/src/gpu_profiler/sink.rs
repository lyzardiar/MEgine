use super::*;
use crate::pbr_pipeline::frame_debug_3d::{DebugEvent, DebugPass, FrameDebug3d, FrameDebugFeatures};
use me_gpu::{MAX_TIMESTAMP_PASSES, graph::GraphNodeId};

/// Pass-only observer. One instance spans all submissions of the selected viewport.
pub struct LiveGpuTimingSink<'a> {
    profiler: &'a mut LiveGpuProfiler,
    slot: usize,
    request: Reservation,
    compute: bool,
    submit_label: &'static str,
    timed: u32,
    resolved: [u8; MAX_TIMESTAMP_PASSES as usize],
    resolves: usize,
    finished: bool,
}

impl<'a> LiveGpuTimingSink<'a> {
    pub(super) fn new(profiler: &'a mut LiveGpuProfiler, slot: usize, request: Reservation, compute: bool) -> Self {
        Self { profiler, slot, request, compute, submit_label: "", timed: 0,
            resolved: [0; MAX_TIMESTAMP_PASSES as usize], resolves: 0, finished: false }
    }

    fn frame(&mut self) -> &mut ProfilerFrameSample {
        self.profiler.session.history.as_mut().unwrap().frame_mut(self.request.identity.frame_no).unwrap()
    }

    fn pass(&mut self, label: &str, node: Option<GraphNodeId>, compute: bool) -> Option<u32> {
        let started = self.profiler.overhead_started();
        let submit_label = self.submit_label;
        let supported = !compute || self.compute;
        let frame = self.frame();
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
    pub fn finish(mut self, gpu: &GpuDevice) {
        let started = self.profiler.overhead_started();
        self.finished = true;
        if self.timed == 0 {
            self.profiler.session.settle(self.slot, Ok(&[]));
        } else if self.resolves != 0 && u32::from(self.resolved[self.resolves - 1]) == self.timed {
            self.profiler.ring.as_mut().unwrap().request_readback(gpu, self.slot, self.request.id, &self.resolved[..self.resolves]);
            self.profiler.session.counters.io.copies_encoded += self.resolves as u64;
            self.profiler.session.counters.io.maps_requested += 1;
        } else {
            self.profiler.session.settle(self.slot, Err(()));
        }
        self.profiler.add_overhead(started);
    }
}

impl Drop for LiveGpuTimingSink<'_> {
    fn drop(&mut self) {
        if !self.finished { self.profiler.session.settle(self.slot, Err(())); }
    }
}

impl FrameDebug3d for LiveGpuTimingSink<'_> {
    fn stopped(&self) -> bool { false }
    fn captures_draw_events(&self) -> bool { false }
    fn features(&self) -> FrameDebugFeatures { FrameDebugFeatures::CULLED_NODE_NAMES }
    fn graph_culled_node(&mut self, name: &str) { self.frame().culled_nodes.push(GpuPassLabel::new(name)); }
    fn graph_compiled(&mut self, culled_passes: usize) { self.frame().culled_passes += culled_passes; }
    fn begin_submit(&mut self, label: &'static str) { self.submit_label = label; }
    fn begin_pass(&mut self, pass: &DebugPass<'_>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let index = self.pass(pass.label, pass.graph.map(|node| node.node_id), false)?;
        Some(self.profiler.ring.as_ref()?.render_writes(self.slot, index))
    }
    fn begin_compute_pass(&mut self, label: &str) -> Option<wgpu::ComputePassTimestampWrites<'_>> {
        let index = self.pass(label, None, true)?;
        Some(self.profiler.ring.as_ref()?.compute_writes(self.slot, index))
    }
    fn event(&mut self, _: DebugEvent) {}
    fn end_pass(&mut self, _: &GpuDevice, _: &mut wgpu::CommandEncoder, _: &DebugPass<'_>) {}
    fn end_submit(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let started = self.profiler.overhead_started();
        let start = self.resolves.checked_sub(1).map_or(0, |index| u32::from(self.resolved[index]));
        if self.timed > start {
            self.profiler.ring.as_ref().unwrap().resolve(encoder, self.slot, start, self.timed);
            self.resolved[self.resolves] = self.timed as u8;
            self.resolves += 1;
            self.profiler.session.counters.io.resolves_encoded += 1;
        }
        self.profiler.add_overhead(started);
    }
}
