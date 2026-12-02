//! Fixed schedule and acceptance thresholds for the offscreen overhead benchmark.

use serde::Serialize;
use serde_json::{Value, json};

pub(super) const WARMUP: usize = 60;
pub(super) const ROUNDS: usize = 5;
pub(super) const SEGMENT: usize = 150;
pub(super) const SAMPLES_PER_MODE: usize = 2 * ROUNDS * SEGMENT;
pub(super) const MAX_SLOT_EXHAUSTED: u64 = 3;
pub(super) const SCHEDULE: [usize; 6] = [0, 1, 2, 2, 1, 0];

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub(super) struct Traffic {
    pub query_set_creations: u64,
    pub buffer_creations: u64,
    pub query_writes_encoded: u64,
    pub resolves: u64,
    pub copies: u64,
    pub buffer_maps_requested: u64,
    pub polls: u64,
    pub waits: u64,
    pub dropped_slot_exhausted_frames: u64,
}

impl Traffic {
    pub(super) fn is_idle(self) -> bool {
        self.query_set_creations == 0 && self.buffer_creations == 0 && self.query_writes_encoded == 0
            && self.resolves == 0 && self.copies == 0 && self.buffer_maps_requested == 0 && self.polls == 0 && self.waits == 0
            && self.dropped_slot_exhausted_frames == 0
    }

    pub(super) fn since(self, earlier: Self) -> Self {
        Self {
            query_set_creations: self.query_set_creations - earlier.query_set_creations,
            buffer_creations: self.buffer_creations - earlier.buffer_creations,
            query_writes_encoded: self.query_writes_encoded - earlier.query_writes_encoded,
            resolves: self.resolves - earlier.resolves,
            copies: self.copies - earlier.copies,
            buffer_maps_requested: self.buffer_maps_requested - earlier.buffer_maps_requested,
            polls: self.polls - earlier.polls,
            waits: self.waits - earlier.waits,
            dropped_slot_exhausted_frames: self.dropped_slot_exhausted_frames - earlier.dropped_slot_exhausted_frames,
        }
    }
}

#[derive(Default)]
pub(super) struct Samples {
    pub render_submit_us: Vec<f64>,
    pub cpu_frame_us: Vec<f64>,
    pub direct_us: Vec<f64>,
}

#[derive(Serialize)]
struct Percentiles { p50: f64, p95: f64 }

fn percentiles(samples: &mut [f64]) -> Percentiles {
    samples.sort_unstable_by(f64::total_cmp);
    let rank = |percent: usize| samples[(percent * samples.len()).div_ceil(100) - 1];
    Percentiles { p50: rank(50), p95: rank(95) }
}

pub(super) fn evaluate(mut samples: [Samples; 3], traffic: [Traffic; 3], hardware: bool) -> Result<(Value, bool), String> {
    for (index, mode) in samples.iter().enumerate() {
        if [&mode.render_submit_us, &mode.cpu_frame_us, &mode.direct_us].iter()
            .any(|series| series.len() != SAMPLES_PER_MODE || series.iter().any(|v| !v.is_finite() || *v < 0.0))
        {
            return Err(format!("mode {index} requires {SAMPLES_PER_MODE} finite nonnegative samples in each series"));
        }
    }
    let [a, b, c] = &mut samples;
    let off_render = percentiles(&mut a.render_submit_us);
    let inactive_render = percentiles(&mut b.render_submit_us);
    let inactive_cpu = percentiles(&mut b.cpu_frame_us);
    let active_cpu = percentiles(&mut c.cpu_frame_us);
    let direct = percentiles(&mut c.direct_us);
    let inactive_delta = (inactive_render.p50 - off_render.p50).abs();
    let active_delta = active_cpu.p50 - inactive_cpu.p50;
    let [off, inactive, live] = traffic;
    let runtime_buffer_creations = traffic.iter().map(|t| t.buffer_creations).sum::<u64>();
    let frames = SAMPLES_PER_MODE as u64;
    let complete_live_traffic = live.dropped_slot_exhausted_frames <= MAX_SLOT_EXHAUSTED
        && frames.checked_sub(live.dropped_slot_exhausted_frames).is_some_and(|captured| {
            live.buffer_maps_requested == captured && live.resolves == captured && live.copies == captured
                && live.polls <= frames && live.query_writes_encoded > 0
        });
    let checks = [
        ("direct_cpu_budget", !hardware || (direct.p50 <= 50.0 && direct.p95 <= 150.0)),
        ("inactive_delta_and_idle", (!hardware || inactive_delta <= 15.0) && off.is_idle() && inactive.is_idle()),
        ("end_to_end_cpu_budget", !hardware || active_delta <= 100.0),
        ("steady_state_allocation_and_drops", runtime_buffer_creations == 0
            && traffic.iter().all(|t| t.query_set_creations == 0 && t.waits == 0)
            && if hardware { complete_live_traffic } else { live.is_idle() }),
    ];
    let passed = checks.iter().all(|(_, passed)| *passed);
    let checks: std::collections::BTreeMap<_, _> = checks.into_iter().collect();
    let status = match (passed, hardware) { (false, _) => "failed", (true, true) => "passed", (true, false) => "hardware_unavailable" };
    Ok((json!({
        "status": status, "checks": checks, "samples_per_mode": [a.cpu_frame_us.len(), b.cpu_frame_us.len(), c.cpu_frame_us.len()],
        "schedule": ["A", "B", "C", "C", "B", "A"], "warmup_frames_per_mode": WARMUP, "rounds": ROUNDS, "frames_per_segment": SEGMENT,
        "direct_profiler_cpu_us": hardware.then_some(direct), "inactive_delta_us": inactive_delta,
        "active_vs_inactive_cpu_delta_us": hardware.then_some(active_delta),
        "runtime_buffer_creations": runtime_buffer_creations,
        "slot_exhaustion_budget": MAX_SLOT_EXHAUSTED, "live_ring_slots": me_gpu::LIVE_RING_SLOTS,
        "hard_disabled_mode_a": off, "inactive_mode_b": inactive, "live_mode_c": live
    }), passed))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> [Samples; 3] {
        std::array::from_fn(|_| Samples {
            render_submit_us: vec![100.0; SAMPLES_PER_MODE],
            cpu_frame_us: vec![150.0; SAMPLES_PER_MODE],
            direct_us: vec![10.0; SAMPLES_PER_MODE],
        })
    }

    #[test]
    fn gp07_uses_measured_samples_and_rejects_each_failed_gate() {
        let frames = SAMPLES_PER_MODE as u64;
        let live = Traffic { query_writes_encoded: 2 * frames, buffer_maps_requested: frames,
            resolves: frames, copies: frames, polls: frames, ..Default::default() };
        let base = [Traffic::default(), Traffic::default(), live];
        assert!(evaluate(samples(), base, true).unwrap().1);
        assert!(!evaluate(samples(), [Traffic::default(), Traffic::default(), Traffic::default()], true).unwrap().1);
        for partial in [
            Traffic { buffer_maps_requested: frames - 1, ..live },
            Traffic { resolves: frames - 1, copies: frames - 1, ..live },
            Traffic { copies: frames - 1, ..live },
            Traffic { resolves: 2 * frames, copies: 2 * frames, ..live },
            Traffic { polls: frames + 1, ..live },
        ] {
            assert!(!evaluate(samples(), [base[0], base[1], partial], true).unwrap().1);
        }
        for dropped in 0..=MAX_SLOT_EXHAUSTED + 1 {
            let captured = frames - dropped;
            let traffic = Traffic { dropped_slot_exhausted_frames: dropped, resolves: captured,
                copies: captured, buffer_maps_requested: captured, ..live };
            assert_eq!(evaluate(samples(), [base[0], base[1], traffic], true).unwrap().1,
                dropped <= MAX_SLOT_EXHAUSTED);
        }
        assert!(!evaluate(samples(), [base[0], base[1], Traffic {
            dropped_slot_exhausted_frames: u64::MAX, ..live
        }], true).unwrap().1);
        for mode in 0..3 {
            let mut source = samples();
            match mode {
                0 => source[2].direct_us.fill(151.0),
                1 => source[1].render_submit_us.fill(116.0),
                _ => source[2].cpu_frame_us.fill(251.0),
            }
            assert!(!evaluate(source, base, true).unwrap().1);
        }
        let mut traffic = base;
        traffic[2].buffer_creations = 1;
        assert!(!evaluate(samples(), traffic, true).unwrap().1);
        let mut short = samples();
        short[0].direct_us.pop();
        assert!(evaluate(short, base, true).is_err());
    }
}
