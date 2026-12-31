use super::{CpuSample, Run, Traffic, micros};
use me_gpu::{GpuDevice, wgpu::{self, wgc::finish_trace::RenderPrePassTotals}};
use me_render::{frame_debugger::TimestampUnavailable, gpu_profiler::{FrameGpuState, GpuPassTiming, GpuProfilerCounters, LiveGpuProfiler, LiveGpuTimingMode}, render_cpu_profile::{FinishSubmission, FinishTrace, Timings}};
use serde_json::{Value, json};
use std::collections::VecDeque;

impl Traffic {
    pub(super) fn read(profiler: &LiveGpuProfiler) -> Self {
        Self::from_counters(profiler.counters())
    }

    fn from_counters(counters: GpuProfilerCounters) -> Self {
        let io = counters.io;
        Self {
            query_set_creations: io.query_sets_created, buffer_creations: io.buffers_created, query_writes_encoded: io.query_writes_encoded,
            resolves: io.resolves_encoded, copies: io.copies_encoded, buffer_maps_requested: io.maps_requested, polls: io.polls,
            waits: io.waits, dropped_slot_exhausted_frames: counters.dropped_slot_exhausted_frames,
        }
    }
}

pub(super) fn device(gpu: &GpuDevice) -> Value {
    let adapter = gpu.adapter.get_info();
    json!({
        "adapter": adapter.name, "backend": format!("{:?}", adapter.backend), "driver": adapter.driver, "driver_info": adapter.driver_info,
        "software": gpu.caps.is_software, "adapter_features": format!("{:?}", gpu.adapter.features()),
        "device_features": format!("{:?}", gpu.device.features()),
        "device_timestamp_query": gpu.device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
        "timestamp_query_disabled_by_config": gpu.caps.timestamp_query_disabled_by_config
    })
}

pub(super) fn timing_name(profiler: &LiveGpuProfiler) -> &'static str {
    match profiler.timing_mode() {
        Some(LiveGpuTimingMode::Hardware { .. }) => "Hardware",
        Some(LiveGpuTimingMode::Unsupported { reason: TimestampUnavailable::DisabledByFlag }) => "DisabledByFlag",
        Some(LiveGpuTimingMode::Unsupported { reason: TimestampUnavailable::AdapterFeatureMissing }) => "AdapterFeatureMissing",
        None => "Uninitialized",
    }
}

#[derive(Clone, Copy)]
pub(super) struct CounterSnapshot {
    count: GpuProfilerCounters,
    in_flight_frames: usize,
    ring_allocated: bool,
}

pub(super) fn counters(profiler: &LiveGpuProfiler) -> CounterSnapshot {
    CounterSnapshot { count: profiler.counters(), in_flight_frames: profiler.in_flight_count(), ring_allocated: profiler.has_gpu_pool() }
}

impl CounterSnapshot {
    pub(super) fn traffic(self) -> Traffic { Traffic::from_counters(self.count) }

    pub(super) fn json(self) -> Value {
        let count = self.count;
        json!({
            "completed_gpu_frames": count.completed_gpu_frames, "late_discarded_frames": count.late_discarded_frames,
            "dropped_slot_exhausted_frames": count.dropped_slot_exhausted_frames, "truncated_pass_frames": count.truncated_pass_frames,
            "aborted_readback_frames": count.aborted_readback_frames, "anomalous_counter_frames": count.anomalous_counter_frames,
            "in_flight_frames": self.in_flight_frames, "ring_allocated": self.ring_allocated, "traffic": self.traffic(),
        })
    }
}

pub(super) fn continuous(run: &Run, cpu: &VecDeque<(u64, CpuSample)>) -> Value {
    let profiler = &run.profiler;
    let include_hud_submit = run.hud_submit_mode.is_some();
    let timing = match profiler.timing_mode() {
        Some(LiveGpuTimingMode::Hardware { timestamp_period_ns, supports_compute_timestamps }) => Some((timestamp_period_ns, supports_compute_timestamps)),
        _ => None,
    };
    let frames: Vec<_> = cpu.iter().map(|(frame_no, sample)| {
        let frame_no = *frame_no;
        let row = profiler.frame(frame_no);
        let gpu = row.and_then(|row| match row.gpu_state { FrameGpuState::Ready(report) => Some(report), _ => None });
        let passes: Vec<_> = row.into_iter().flat_map(|row| row.passes.iter()).map(|pass| {
            let (state, ticks) = match pass.timing {
                GpuPassTiming::Measured { start_tick, end_tick, .. } => ("Measured", Some([start_tick, end_tick])),
                GpuPassTiming::Pending => ("Pending", None),
                GpuPassTiming::UnsupportedOnBackend => ("UnsupportedOnBackend", None),
                GpuPassTiming::Truncated => ("Truncated", None),
                GpuPassTiming::Unavailable => ("Unavailable", None),
            };
            json!({ "pass_index": pass.pass_index, "label": pass.label.as_str(), "submit": pass.submit_label,
                "category": format!("{:?}", pass.category), "state": state, "raw_ticks": ticks, "gpu_ms": pass.gpu_ms(),
                "share_pct": gpu.zip(pass.gpu_ms()).and_then(|(gpu, ms)| gpu.share_pct(ms)) })
        }).collect();
        let (state, reason) = match row.map(|row| row.gpu_state) {
            Some(FrameGpuState::Pending) => ("Pending", None),
            Some(FrameGpuState::Ready(_)) => ("Ready", None),
            Some(FrameGpuState::Dropped(reason)) => ("Dropped", Some(format!("{reason:?}"))),
            Some(FrameGpuState::NotSampled(reason)) => ("NotSampled", Some(format!("{reason:?}"))),
            None => ("Unavailable", Some(timing_name(profiler).to_owned())),
        };
        let mut frame = json!({ "frame_no": frame_no, "target": "Player", "session_epoch": row.map(|row| row.identity.session_epoch),
            "device_generation": row.map(|row| row.identity.device_generation), "cpu_frame_ms": micros(sample.frame) / 1000.0,
            "cpu_pacing_wait_ms": micros(sample.pacing_wait) / 1000.0,
            "cpu_render_submit_ms": micros(sample.render_submit) / 1000.0, "profiler_cpu_overhead_us": sample.direct_us,
            "geometry": sample.geometry.map(|g| json!({
                "mesh_draws": g.mesh_draws, "mesh_instances": g.mesh_instances, "mesh_triangles": g.mesh_triangles,
                "mesh_mdi_calls": g.mesh_mdi_calls, "mesh_mdi_draws": g.mesh_mdi_draws,
                "saved_mesh_draws": g.saved_mesh_draws(), "culled_meshes": g.culled_meshes, "occluded_meshes": g.occluded_meshes, "local_lights_uploaded": g.local_lights_uploaded,
                "shadow_draws": g.shadow_draws, "shadow_instances": g.shadow_instances, "culled_shadow_instances": g.culled_shadow_instances,
                "shadow_mdi_calls": g.shadow_mdi_calls, "shadow_mdi_draws": g.shadow_mdi_draws,
                "reused_shadow_views": g.reused_shadow_views,
            })),
            "state": state, "reason": reason, "gpu_frame_span_ms": gpu.and_then(|r| r.gpu_frame_span_ms),
            "gpu_pass_sum_ms": gpu.and_then(|r| r.gpu_pass_sum_ms), "gpu_envelope_span_ms": gpu.and_then(|r| r.gpu_envelope_span_ms),
            "gpu_bubble_ms": gpu.and_then(|r| r.gpu_bubble_ms), "truncated_passes": gpu.map(|r| r.truncated_passes),
            "culled_graph_passes": row.map(|r| r.culled_passes),
            "culled_graph_nodes": row.map(|r| r.culled_nodes.iter().map(|name| name.as_str()).collect::<Vec<_>>()), "passes": passes });
        if include_hud_submit {
            frame["hud_batches"] = json!(sample.overlay.batches);
            frame["hud_quads"] = json!(sample.overlay.quads);
        }
        if let Some(timings) = &sample.render_cpu {
            frame["cpu_render_phases"] = cpu_render_phases(timings, include_hud_submit);
            if timings.forward_prewarm_workers != 0 || timings.forward_prewarm_failures != 0 {
                frame["forward_prewarm"] = json!({ "mode": if run.cpu_capture_options.join_at_forward { "late" } else { "early" },
                    "workers": timings.forward_prewarm_workers, "creations": timings.forward_prewarm_creations,
                    "worker_compile_ms": timings.forward_prewarm_compile_time.as_secs_f64() * 1000.0,
                    "join_ms": timings.forward_prewarm_join_time.as_secs_f64() * 1000.0, "spawn_failures": timings.forward_prewarm_failures });
            }
            if let Some(trace) = timings.finish_trace.as_deref() {
                frame["finish_trace"] = finish_scopes(trace, include_hud_submit);
            }
        }
        frame
    }).collect();
    let window = profiler.window_stats(None);
    json!({
        "schema_version": 1, "gpu_timing_mode": timing_name(profiler), "device": device(&run.gpu),
        "timestamp_period_ns": timing.map(|(period, _)| period), "supports_compute_timestamps": timing.map(|(_, compute)| compute),
        "frames_rendered": run.frame_no, "latest_completed_frame": profiler.latest_completed_frame(),
        "target_size": run.canvas.target_size(), "counters": counters(profiler).json(), "frames": frames,
        "window": { "valid_count": window.valid_count, "ready_count": window.ready_count, "dropped_count": window.dropped_count,
            "drop_rate_pct": window.drop_rate_pct, "min": window.min, "mean": window.mean, "p50": window.p50, "p95": window.p95, "max": window.max }
    })
}

fn cpu_render_phases(timings: &Timings, include_hud_submit: bool) -> Value {
    let mut phases: serde_json::Map<String, Value> = timings.phases()
        .filter(|(name, _)| include_hud_submit || !matches!(*name, "combined_encoder_finish_ms" | "combined_queue_submit_ms"))
        .map(|(name, time)| (name.to_owned(), json!(time.as_secs_f64() * 1000.0))).collect();
    phases.insert("render_submissions".into(), json!(timings.render_submissions));
    phases.insert("urp_forward_pso_creations".into(), json!(timings.urp_forward_pso_creations));
    phases.insert("urp_transient_texture_allocations".into(), json!(timings.urp_transient_texture_allocations));
    if include_hud_submit { phases.insert("combined_submissions".into(), json!(timings.combined_submissions)); }
    Value::Object(phases)
}

fn finish_scopes(trace: &FinishTrace, include_hud_submit: bool) -> Value {
    let mut report = json!({ "urp": trace.urp.as_ref().map(finish_submission), "render_2d": trace.render_2d.as_ref().map(finish_submission) });
    if include_hud_submit { report["combined"] = json!(trace.combined.as_ref().map(finish_submission)); }
    report
}

fn finish_submission(submission: &FinishSubmission) -> Value {
    let stages: serde_json::Map<String, Value> = submission.stages().map(|(name, totals)| {
        (name.to_owned(), json!({ "calls": totals.calls, "wall_ns": totals.wall_ns, "thread_cycles": totals.thread_cycles }))
    }).collect();
    let mut summary = json!({
        "calls": submission.totals.calls, "start_ns": submission.start_ns, "end_ns": submission.end_ns,
        "wall_ns": submission.totals.wall_ns, "thread_id": submission.thread_id, "thread_cycles": submission.totals.thread_cycles,
        "stages": stages,
    });
    if let Some(begin) = submission.vk_begin() {
        let times = |sample: me_gpu::wgpu::wgc::finish_trace::BeginTimes| {
            json!({ "calls": sample.calls, "wall_ns": sample.wall_ns, "max_wall_ns": sample.max_wall_ns })
        };
        let mut detail = times(begin.total);
        detail["refill_calls"] = json!(begin.refill_calls);
        detail["first_free_count"] = json!(begin.first_free_count);
        detail["from_refill"] = times(begin.from_refill);
        detail["already_free"] = times(begin.already_free);
        detail["unclassified"] = times(begin.unclassified);
        summary["vk_begin"] = detail;
    }
    add_render_pre_pass(&mut summary, submission.render_pre_pass());
    summary
}

fn add_render_pre_pass(summary: &mut Value, totals: &RenderPrePassTotals) {
    if totals.calls != 0 {
        summary["render_pre_pass"] = json!({ "calls": totals.calls, "empty_barrier_pairs": totals.empty_barrier_pairs, "empty": totals.empty });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_submission_report_omits_render_pre_pass_without_samples() {
        let original = json!({ "calls": 1, "wall_ns": 12 });
        let mut summary = original.clone();
        add_render_pre_pass(&mut summary, &RenderPrePassTotals { calls: 0, empty_barrier_pairs: 0, empty: 0 });
        assert_eq!(summary, original);
        add_render_pre_pass(&mut summary, &RenderPrePassTotals { calls: 3, empty_barrier_pairs: 2, empty: 1 });
        assert_eq!(summary, json!({ "calls": 1, "wall_ns": 12, "render_pre_pass": { "calls": 3, "empty_barrier_pairs": 2, "empty": 1 } }));
    }

    #[test]
    fn hud_submit_frame_report_keeps_baseline_keys_and_adds_combined_detail_on_request() {
        let mut timings = Timings::default();
        timings.render_submissions = 2;
        let original = cpu_render_phases(&timings, false);
        assert_eq!(original["render_submissions"], 2);
        for key in ["combined_submissions", "combined_encoder_finish_ms", "combined_queue_submit_ms"] {
            assert!(original.get(key).is_none());
        }
        let split = cpu_render_phases(&timings, true);
        assert_eq!(split["render_submissions"], 2);
        assert_eq!(split["combined_submissions"], 0);
        for key in ["urp_encoder_finish_ms", "render_2d_encoder_finish_ms"] { assert_eq!(split[key], original[key]); }

        timings.render_submissions = 1;
        timings.combined_submissions = 1;
        let combined = cpu_render_phases(&timings, true);
        assert_eq!(combined["render_submissions"], 1);
        assert_eq!(combined["combined_submissions"], 1);
        assert!(combined["combined_encoder_finish_ms"].is_number());
        assert!(combined["combined_queue_submit_ms"].is_number());

        let trace = FinishTrace::default();
        assert_eq!(finish_scopes(&trace, false), json!({ "urp": null, "render_2d": null }));
        assert_eq!(finish_scopes(&trace, true), json!({ "urp": null, "render_2d": null, "combined": null }));
    }
}
