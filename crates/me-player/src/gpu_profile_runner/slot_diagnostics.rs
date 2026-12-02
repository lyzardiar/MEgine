//! GP-07 capture metadata. Only the live mode records slot transitions.

use super::{Run, benchmark};
use me_app::Time;
use me_render::gpu_profiler::LiveGpuProfiler;
use serde::Serialize;
use serde_json::{Value, json};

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
}

impl BenchmarkSlotDiagnostics {
    pub(super) fn enable(profiler: &mut LiveGpuProfiler) -> Option<Self> {
        std::env::var_os("ME_GP07_SLOT_TRACE")?;
        // Include warmup, the entire measured window and the existing three drain ticks.
        profiler.enable_slot_trace(benchmark::WARMUP + benchmark::SAMPLES_PER_MODE + 3);
        Some(Self { measured_start: [0; 3], segments: Vec::with_capacity(benchmark::ROUNDS * benchmark::SCHEDULE.len()) })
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
        let complete = trace.lost_events == 0
            && traced_slot_exhaustions == modes[2].profiler.counters().dropped_slot_exhausted_frames
            && measured_fixed_steps == [benchmark::SAMPLES_PER_MODE as u64; 3];
        result["slot_trace"] = json!({
            "schema_version": 1, "mode": "C", "slot_count": me_gpu::LIVE_RING_SLOTS, "target_size": modes[2].canvas.target_size(),
            "fixed_step_seconds": modes.each_ref().map(|mode| mode.app.world.resource::<Time>().fixed_step_seconds()),
            "measured_fixed_steps": measured_fixed_steps, "first_measured_host_frame": benchmark::WARMUP + 1,
            "last_measured_host_frame": modes[2].frame_no, "segments": self.segments,
            "traced_slot_exhaustions": traced_slot_exhaustions, "trace": trace
        });
        complete
    }
}
