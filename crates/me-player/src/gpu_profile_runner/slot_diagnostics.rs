//! GP-07 capture metadata. Only the live mode records slot transitions.

use super::{CpuSample, Run, benchmark};
use me_app::Time;
use me_gpu::wgpu::wgc::readback_trace::{ReadbackEventKind, ReadbackTrace, readback_trace_time_ns};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

#[derive(Serialize)]
struct Segment {
    round: usize,
    position: usize,
    mode: &'static str,
    first_host_frame: u64,
    last_host_frame: u64,
}

pub(super) struct BenchmarkSlotDiagnostics {
    measured_start: [u64; 3],
    segments: Vec<Segment>,
    queues: Option<[QueueTrace; 2]>,
}

#[derive(Serialize)]
struct HostFrame {
    frame: u64,
    start_ns: u64,
    end_ns: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    urp: Option<UrpFrame>,
}

#[derive(Serialize)]
struct UrpFrame {
    finish_start_ns: Option<u64>,
    finish_end_ns: Option<u64>,
    finish_calls: u32,
    pre_poll_ms: f64,
    pre_poll_calls: u32,
    pre_poll_errors: u32,
}

pub(super) struct QueueTrace {
    native: Arc<ReadbackTrace>,
    host_frames: Vec<HostFrame>,
}

impl QueueTrace {
    pub(super) fn new(run: &Run) -> Option<Self> {
        let probe = run.gpu.device.create_buffer(&me_gpu::wgpu::BufferDescriptor {
            label: Some("gpu-profile-queue-trace"), size: 8, usage: me_gpu::wgpu::BufferUsages::MAP_READ | me_gpu::wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let buffer = probe.enable_readback_trace(65_536)?;
        let native = buffer.trace().clone();
        native.enable_queue_tracking();
        Some(Self { native,
            host_frames: Vec::with_capacity(benchmark::WARMUP + benchmark::SAMPLES_PER_MODE) })
    }

    pub(super) fn frame_start(&self) -> u64 { readback_trace_time_ns() }

    pub(super) fn frame_end(&mut self, frame: u64, start_ns: u64, sample: &CpuSample) {
        let end_ns = readback_trace_time_ns();
        let urp = sample.render_cpu.as_ref().map(|timings| UrpFrame {
            finish_start_ns: timings.urp_finish_start_ns, finish_end_ns: timings.urp_finish_end_ns,
            finish_calls: timings.urp_finish_calls, pre_poll_ms: timings.urp_pre_poll_time.as_secs_f64() * 1000.0,
            pre_poll_calls: timings.urp_pre_poll_calls, pre_poll_errors: timings.urp_pre_poll_errors,
        });
        self.host_frames.push(HostFrame { frame, start_ns, end_ns, urp });
    }

    pub(super) fn continuous_report(self, pre_poll: bool, frame_loop: Duration, gpu_drain: Duration) -> Value {
        let frames = self.host_frames.len();
        let elapsed = frame_loop + gpu_drain;
        let (mut report, _) = self.report();
        report["schema_version"] = json!(1);
        report["event_columns"] = json!(["time_ns", "kind", "submission_index", "last_observed_fence"]);
        report["urp_pre_poll_enabled"] = json!(pre_poll);
        report["frame_loop_ms"] = json!(frame_loop.as_secs_f64() * 1000.0);
        report["gpu_drain_ms"] = json!(gpu_drain.as_secs_f64() * 1000.0);
        report["gpu_completed_frames_per_second"] = json!(frames as f64 / elapsed.as_secs_f64());
        report
    }

    fn report(self) -> (Value, bool) {
        let (events, lost) = self.native.snapshot();
        let mut submit_count = 0;
        let rows: Vec<_> = events.into_iter().filter_map(|event| {
            let name = match event.kind {
                ReadbackEventKind::QueueSubmitStart => "submit_start",
                ReadbackEventKind::QueueSubmitEnd => { submit_count += 1; "submit_end" }
                ReadbackEventKind::Fence => "fence",
                _ => return None,
            };
            Some((event.time_ns, name, event.submission, event.fence))
        }).collect();
        let complete = lost == 0 && submit_count >= self.host_frames.len()
            && self.host_frames.len() == benchmark::WARMUP + benchmark::SAMPLES_PER_MODE;
        (json!({ "host_frames": self.host_frames, "events": rows, "lost_events": lost }), complete)
    }
}

impl BenchmarkSlotDiagnostics {
    pub(super) fn enable(modes: &mut [Run; 3]) -> Result<Option<Self>, String> {
        if std::env::var_os("ME_GP07_SLOT_TRACE").is_none() { return Ok(None); }
        let queues = if std::env::var_os("ME_GP07_QUEUE_TRACE").is_some() {
            let queue = |mode| QueueTrace::new(&modes[mode]).ok_or("GP-07 queue tracing needs a native wgpu device");
            Some([queue(1)?, queue(2)?])
        } else { None };
        // Include warmup, the entire measured window and the existing three drain ticks.
        modes[2].profiler.enable_slot_trace(benchmark::WARMUP + benchmark::SAMPLES_PER_MODE + 3);
        Ok(Some(Self { measured_start: [0; 3], segments: Vec::with_capacity(benchmark::ROUNDS * benchmark::SCHEDULE.len()), queues }))
    }

    pub(super) fn frame(&mut self, mode: usize, run: &mut Run) -> Result<super::CpuSample, String> {
        if let Some(queues) = &mut self.queues && let Some(index) = mode.checked_sub(1) {
            let start_ns = readback_trace_time_ns();
            let sample = run.frame()?;
            queues[index].host_frames.push(HostFrame { frame: run.frame_no, start_ns, end_ns: readback_trace_time_ns(), urp: None });
            Ok(sample)
        } else { run.frame() }
    }

    pub(super) fn measured_start(&mut self, modes: &[Run; 3]) {
        self.measured_start = modes.each_ref().map(|mode| mode.app.world.resource::<Time>().frame_count);
    }

    pub(super) fn segment(&mut self, round: usize, position: usize, mode: usize, first_host_frame: u64, last_host_frame: u64) {
        self.segments.push(Segment { round: round + 1, position: position + 1, mode: ["A", "B", "C"][mode],
            first_host_frame, last_host_frame });
    }

    pub(super) fn attach(self, modes: &mut [Run; 3], result: &mut Value) -> bool {
        let trace = modes[2].profiler.take_slot_trace().expect("GP-07 diagnostics enabled before warmup");
        let measured_fixed_steps = std::array::from_fn::<_, 3, _>(|mode| {
            modes[mode].app.world.resource::<Time>().frame_count - self.measured_start[mode]
        });
        let traced_slot_exhaustions = trace.slot_exhaustions();
        let mut complete = trace.lost_events == 0
            && traced_slot_exhaustions == modes[2].profiler.counters().dropped_slot_exhausted_frames
            && measured_fixed_steps == [benchmark::SAMPLES_PER_MODE as u64; 3];
        result["slot_trace"] = json!({
            "schema_version": 1, "mode": "C", "slot_count": me_gpu::LIVE_RING_SLOTS, "target_size": modes[2].canvas.target_size(),
            "fixed_step_seconds": modes.each_ref().map(|mode| mode.app.world.resource::<Time>().fixed_step_seconds()),
            "measured_fixed_steps": measured_fixed_steps, "first_measured_host_frame": benchmark::WARMUP + 1,
            "last_measured_host_frame": modes[2].frame_no, "segments": self.segments,
            "traced_slot_exhaustions": traced_slot_exhaustions, "trace": trace
        });
        if let Some(queues) = self.queues {
            let [(b, clean_b), (c, clean_c)] = queues.map(QueueTrace::report);
            complete &= clean_b && clean_c;
            result["queue_trace"] = json!({ "schema_version": 1,
                "event_columns": ["time_ns", "kind", "submission_index", "last_observed_fence"], "B": b, "C": c });
        }
        complete
    }
}
