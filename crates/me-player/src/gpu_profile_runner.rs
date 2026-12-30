//! Fixed-step offscreen reports through the shared asynchronous profiler.

mod benchmark;
mod report;
mod slot_diagnostics;

use crate::{StartupProfile, args::Options, begin_player_session, canvas::PlayerCanvas, load_app, presentation::Presentation};
use benchmark::{Samples, Traffic};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, OrderedQuadStats};
use me_render::{FrameTarget, gpu_profiler::{FrameGpuState, GpuDropReason, LiveGpuProfiler, LiveGpuTimingMode, TargetViewport}};
use me_render::render_cpu_profile::{self, FinishTraceMode, Phase};
use me_script::ScriptHost;
use serde_json::json;
use std::{collections::VecDeque, ffi::OsStr, path::Path, sync::Arc, time::{Duration, Instant}};

const GENERATION: u64 = 1;
const HUD_SUBMIT: &str = "MENGINE_GPU_PROFILE_HUD_SUBMIT";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HudSubmitMode { Split, Combined }

impl HudSubmitMode {
    fn requested(value: Option<&OsStr>, options: &Options) -> Result<Option<Self>, String> {
        let Some(value) = value else { return Ok(None); };
        let mode = if value == "split" { Self::Split }
            else if value == "combined" { Self::Combined }
            else { return Err(format!("{HUD_SUBMIT} expects split or combined")); };
        if cfg!(target_arch = "wasm32") || options.gpu_profile_report.is_none() || !options.no_gpu_timestamps || options.benchmark_overhead {
            return Err(format!("{HUD_SUBMIT} requires native --gpu-profile-report with --no-gpu-timestamps and without --benchmark-overhead"));
        }
        Ok(Some(mode))
    }

    fn as_str(self) -> &'static str {
        match self { Self::Split => "split", Self::Combined => "combined" }
    }
}

pub(crate) fn run(app: App, project: &Path, scene: Option<&Path>, legacy: Option<&Path>, script: Option<String>, options: &Options, mut startup: StartupProfile) -> Result<(), String> {
    let hud_submit_mode = HudSubmitMode::requested(std::env::var_os(HUD_SUBMIT).as_deref(), options)?;
    let path = options.gpu_profile_report.as_deref().ok_or("missing GPU profile report output path")?;
    let size = [options.width, options.height];
    if options.benchmark_overhead {
        if scene.is_none() { return Err("--benchmark-overhead requires a scene or a project with a startup scene".into()); }
        let mut modes = [
            Run::new(app, device(true)?, project, legacy, script.clone(), size, false, &mut startup)?,
            Run::new(load_app(project, scene, true)?, device(false)?, project, legacy, script.clone(), size, false, &mut startup)?,
            Run::new(load_app(project, scene, true)?, device(false)?, project, legacy, script, size, true, &mut startup)?,
        ];
        return run_benchmark(&mut modes, path);
    }
    let gpu = startup.device(options.no_gpu_timestamps).map_err(|error| format!("initialize GPU profiler device: {error}"))?;
    let mut run = Run::new(app, gpu, project, legacy, script, size, true, &mut startup)?;
    run.hud_submit_mode = hud_submit_mode;
    let depth = options.gpu_profile_max_in_flight;
    let pre_poll = std::env::var_os("MENGINE_GPU_PROFILE_URP_PREPOLL").is_some_and(|value| value == "1");
    if pre_poll && run.gpu.caps.backend != me_gpu::wgpu::Backend::Vulkan { return Err("URP pre-poll requires Vulkan".into()); }
    let prewarm = std::env::var_os("MENGINE_GPU_PROFILE_URP_PSO_PREWARM");
    let join_at_forward = prewarm.as_deref().is_some_and(|value| value == "late");
    let forward_prewarm = join_at_forward || prewarm.as_deref().is_some_and(|value| value == "1");
    if forward_prewarm && run.gpu.caps.backend != me_gpu::wgpu::Backend::Vulkan { return Err("Forward PSO prewarm requires Vulkan".into()); }
    let final_rgba_hash = std::env::var_os("MENGINE_GPU_PROFILE_FINAL_RGBA_HASH").is_some_and(|value| value == "1");
    let trace_finish = match std::env::var_os("MENGINE_GPU_PROFILE_FINISH_TRACE").as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("1") => Some(FinishTraceMode::Full),
        Some("outer") => Some(FinishTraceMode::Outer),
        Some("begin") => Some(FinishTraceMode::Begin),
        _ => None,
    };
    let trace_queue = hud_submit_mode.is_some() || startup.requested() || pre_poll || forward_prewarm || final_rgba_hash || std::env::var_os("MENGINE_GPU_PROFILE_QUEUE_TRACE").is_some_and(|value| value == "1");
    let mut queue_trace = if trace_queue {
        Some(slot_diagnostics::QueueTrace::new(&run).ok_or("queue tracing needs a native wgpu device")?)
    } else { None };
    run.cpu_capture_options = render_cpu_profile::CaptureOptions { trace_urp_finish: trace_queue, trace_finish, poll_before_urp_encode: pre_poll, prewarm_visible_forward: forward_prewarm, join_at_forward };
    run.profile_render_cpu = trace_queue || trace_finish.is_some() || depth.is_some() || std::env::var_os("MENGINE_PROFILE_RENDER_CPU").is_some_and(|value| value == "1");
    let limit = me_render::gpu_profiler::GPU_PROFILER_HISTORY;
    let mut cpu_frames = VecDeque::with_capacity(limit);
    let mut sync_wait = Duration::ZERO;
    let mut submissions = VecDeque::new();
    let mut waits = 0u64;
    let loop_start = trace_queue.then(Instant::now);
    for _ in 0..options.frames {
        let trace_start = queue_trace.as_ref().map(slot_diagnostics::QueueTrace::frame_start);
        let mut sample = run.frame()?;
        // Offscreen diagnostics only. Count waits separately so frame + pacing remains comparable.
        if depth.is_some() {
            submissions.push_back(run.last_submission.take().ok_or("no 2D or URP submission for GPU pacing")?);
        }
        if options.gpu_profile_sync || depth == Some(submissions.len()) {
            let start = Instant::now();
            run.gpu.device.poll(me_gpu::wgpu::PollType::Wait {
                submission_index: submissions.pop_front(), timeout: Some(Duration::from_secs(30)),
            }).map_err(|e| format!("GPU synchronization failed at frame {}: {e}", run.frame_no))?;
            sample.pacing_wait = start.elapsed();
            sync_wait += sample.pacing_wait;
            waits += 1;
        }
        if let Some((trace, start)) = queue_trace.as_mut().zip(trace_start) { trace.frame_end(run.frame_no, start, &sample, hud_submit_mode); }
        if cpu_frames.len() == limit { cpu_frames.pop_front(); }
        cpu_frames.push_back((run.frame_no, sample));
    }
    let queue_report = if let Some((trace, start)) = queue_trace.zip(loop_start) {
        let drain_start = Instant::now();
        run.gpu.device.poll(me_gpu::wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(30)) })
            .map_err(|e| format!("GPU trace final drain failed: {e}"))?;
        let completed = Instant::now();
        let mut report = trace.continuous_report(pre_poll, hud_submit_mode, drain_start - start, completed - drain_start);
        startup.report(&mut report, start, completed);
        report["forward_prewarm_enabled"] = json!(forward_prewarm);
        Some(report)
    } else { None };
    run.finish()?;
    let mut report = report::continuous(&run, &cpu_frames);
    if let Some(mode) = trace_finish {
        report["finish_trace_schema_version"] = json!(1);
        match mode {
            FinishTraceMode::Full => {}
            FinishTraceMode::Outer => report["finish_trace_mode"] = json!("outer"),
            FinishTraceMode::Begin => report["finish_trace_mode"] = json!("begin"),
        }
    }
    if let Some(queue_report) = queue_report { report["queue_trace"] = queue_report; }
    if final_rgba_hash {
        let rgba = run.target.readback_rgba8(&run.gpu).map_err(|e| format!("GPU report RGBA readback failed: {e}"))?;
        report["final_rgba"] = json!({ "frame_no": run.frame_no, "format": "Rgba8UnormSrgb", "bytes": rgba.len(),
            "blake3": blake3::hash(&rgba).to_hex().as_str() });
    }
    if options.gpu_profile_sync {
        report["pacing"] = json!({ "mode": "synchronous", "waits": waits, "wait_ms": sync_wait.as_secs_f64() * 1000.0 });
    } else if let Some(depth) = depth {
        report["pacing"] = json!({ "mode": "bounded", "max_in_flight": depth, "waits": waits, "wait_ms": sync_wait.as_secs_f64() * 1000.0 });
    }
    crate::platformer_capture::write_json(path, &report)?;
    let hardware = matches!(run.profiler.timing_mode(), Some(LiveGpuTimingMode::Hardware { .. }));
    let counters = run.profiler.counters();
    if counters.io.waits != 0 || counters.io.polls > u64::from(options.frames) + 3 {
        return Err(format!("GPU report exceeded its nonblocking poll budget: {}", path.display()));
    }
    if hardware && counters.completed_gpu_frames + counters.dropped_slot_exhausted_frames
        + counters.aborted_readback_frames + counters.anomalous_counter_frames + counters.late_discarded_frames != u64::from(options.frames)
    {
        return Err(format!("GPU report did not settle all {} frames: {}", options.frames, path.display()));
    }
    if !hardware && (run.profiler.has_gpu_pool() || !Traffic::read(&run.profiler).is_idle()) {
        return Err(format!("unavailable GPU timestamps generated profiler work: {}", path.display()));
    }
    println!("GPU profile report {} ({}, {} frames, {} ready)", path.display(), report::timing_name(&run.profiler), options.frames,
        counters.completed_gpu_frames);
    Ok(())
}

fn device(disable_timestamp_query: bool) -> Result<Arc<GpuDevice>, String> {
    GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query, ..Default::default() })
        .map_err(|error| format!("initialize GPU profiler device: {error}"))
}

fn check_script_faults(app: &mut App, phase: impl std::fmt::Display) -> Result<(), String> {
    use std::fmt::Write;

    let Some(mut host) = app.world.get_non_send_mut::<ScriptHost>() else { return Ok(()); };
    // The script host emits normal logs and faults to tracing before queuing them.
    let mut error = None;
    for log in host.drain_faults() {
        let Some(kind) = log.fault_kind else { continue; };
        let error = error.get_or_insert_with(|| format!("GPU profile script fault {phase}"));
        let origin = log.origin;
        let _ = write!(error, "\n  {kind:?} script={:?} hook={:?} script_frame={} slot={:?} entity={:?} stable_id={:?} line={:?} col={:?}: {}",
            origin.script_path, origin.hook, origin.frame, origin.slot_id, origin.entity_name, origin.entity_stable_id, origin.line, origin.col, log.message);
        if !origin.stack_trace.is_empty() { let _ = write!(error, "\n{}", origin.stack_trace); }
    }
    error.map_or(Ok(()), Err)
}

fn finish_scripts(app: &mut App) -> Result<(), String> {
    me_script::end_play_session(&mut app.world);
    check_script_faults(app, "during session teardown")
}

struct Run {
    app: App,
    canvas: PlayerCanvas,
    presentation: Presentation,
    target: OffscreenCaptureTarget,
    gpu: Arc<GpuDevice>,
    profiler: LiveGpuProfiler,
    frame_no: u64,
    hud_submit_mode: Option<HudSubmitMode>,
    profile_render_cpu: bool,
    cpu_capture_options: render_cpu_profile::CaptureOptions,
    last_submission: Option<me_gpu::wgpu::SubmissionIndex>,
}

impl Run {
    fn new(mut app: App, gpu: Arc<GpuDevice>, project: &Path, legacy: Option<&Path>, script: Option<String>, size: [u32; 2], live: bool, startup: &mut StartupProfile) -> Result<Self, String> {
        let canvas = PlayerCanvas::new(&mut app, size[0], size[1], 1.0, gpu.device.limits().max_texture_dimension_2d)?;
        startup.mark("canvas");
        begin_player_session(&mut app, project, script).and_then(|()| check_script_faults(&mut app, "during session startup"))
            .inspect_err(|_| me_script::end_play_session(&mut app.world))?;
        startup.mark("player_session");
        let [width, height] = canvas.target_size();
        let target = OffscreenCaptureTarget::new(&gpu, width, height);
        startup.mark("render_target");
        let presentation = Presentation::prepare(&mut app, gpu.clone(), target.format, project, legacy, None, None, startup).inspect_err(|_| {
            me_script::end_play_session(&mut app.world);
        })?;
        me_scene::camera_follow_2d::begin_play_camera_follow_2d(&mut app.world);
        let mut profiler = LiveGpuProfiler::new();
        profiler.set_recording(live);
        profiler.set_measure_cpu_overhead(live);
        Ok(Self { app, canvas, presentation, target, gpu, profiler, frame_no: 0, hud_submit_mode: None, profile_render_cpu: false,
            cpu_capture_options: render_cpu_profile::CaptureOptions::default(), last_submission: None })
    }

    fn frame(&mut self) -> Result<CpuSample, String> {
        let start = Instant::now();
        if !self.canvas.tick_fixed(&mut self.app) { return Err("GPU profile requires an active viewport".into()); }
        self.frame_no += 1;
        check_script_faults(&mut self.app, format_args!("before rendering frame {}", self.frame_no))?;
        let submit = Instant::now();
        let target = FrameTarget { color: &self.target.view, depth: None, size: self.canvas.target_size(), format: self.target.format };
        let render = || {
            let gpu = &self.gpu;
            let frame_no = self.frame_no;
            let profiler = &mut self.profiler;
            match Phase::ProfilerBegin.measure(move || profiler.begin_prepared_draw(gpu, frame_no, GENERATION, TargetViewport::Player)) {
                Some(mut sink) => {
                    let stats = self.presentation.render_profiled(&mut self.app, gpu, target, &mut sink)?;
                    Phase::ProfilerFinish.measure(|| sink.finish(gpu));
                    Ok(stats)
                }
                None => self.presentation.render_with_stats(&mut self.app, gpu, target),
            }
        };
        let (stats, render_cpu) = if self.profile_render_cpu {
            let mut options = self.cpu_capture_options;
            options.prewarm_visible_forward &= self.frame_no == 1;
            let hud_target = (self.hud_submit_mode == Some(HudSubmitMode::Combined)).then_some(&self.target.view);
            let (stats, timing, submission) = render_cpu_profile::capture_with_hud_target(options, hud_target, render);
            self.last_submission = submission;
            (stats?, Some(timing))
        } else {
            (render()?, None)
        };
        let render_submit = submit.elapsed();
        // Preparing render textures can dispatch more Canvas callbacks, even on the final frame.
        check_script_faults(&mut self.app, format_args!("while rendering frame {}", self.frame_no))?;
        if self.profiler.is_recording() && self.profiler.has_gpu_pool() {
            std::hint::black_box(self.profiler.measure_window_stats(None));
        }
        Ok(CpuSample { frame: start.elapsed(), pacing_wait: Duration::ZERO, render_submit, render_cpu, direct_us: self.profiler.cpu_overhead_us(), geometry: stats.geometry, overlay: stats.overlay })
    }

    fn finish(&mut self) -> Result<(), String> {
        self.profiler.set_recording(false);
        for offset in 1..=3 {
            if self.profiler.in_flight_count() == 0 { break; }
            self.profiler.tick(&self.gpu, self.frame_no + offset, GENERATION);
        }
        finish_scripts(&mut self.app)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.profiler.close(&self.gpu);
        if self.app.world.get_non_send::<ScriptHost>().is_some_and(|host| host.enabled) {
            me_script::end_play_session(&mut self.app.world);
        }
    }
}

struct CpuSample {
    frame: Duration,
    pacing_wait: Duration,
    render_submit: Duration,
    render_cpu: Option<render_cpu_profile::Timings>,
    direct_us: Option<f64>,
    geometry: Option<me_render::GeometryFrameStats>,
    overlay: OrderedQuadStats,
}

fn run_benchmark(modes: &mut [Run; 3], path: &Path) -> Result<(), String> {
    let adapter = modes[0].gpu.adapter.get_info();
    if modes[1..].iter().any(|mode| mode.gpu.adapter.get_info() != adapter) {
        return Err("GPU overhead modes selected different adapters".into());
    }
    let mut diagnostics = slot_diagnostics::BenchmarkSlotDiagnostics::enable(modes)?;
    let mut samples: [Samples; 3] = std::array::from_fn(|_| Samples {
        render_submit_us: Vec::with_capacity(benchmark::SAMPLES_PER_MODE),
        cpu_frame_us: Vec::with_capacity(benchmark::SAMPLES_PER_MODE),
        direct_us: Vec::with_capacity(benchmark::SAMPLES_PER_MODE),
    });
    let mut exhausted_frames = Vec::with_capacity(benchmark::SAMPLES_PER_MODE);
    for (mode, run) in modes.iter_mut().enumerate() {
        for _ in 0..benchmark::WARMUP {
            if let Some(diagnostics) = &mut diagnostics { diagnostics.frame(mode, run)?; }
            else { run.frame()?; }
        }
    }
    if let Some(diagnostics) = &mut diagnostics { diagnostics.measured_start(modes); }
    let hardware = matches!(modes[2].profiler.timing_mode(), Some(LiveGpuTimingMode::Hardware { .. }));
    let warmup = modes.each_ref().map(|mode| report::counters(&mode.profiler));
    let initial = warmup.map(report::CounterSnapshot::traffic);
    for round in 0..benchmark::ROUNDS {
        for (segment, mode) in benchmark::SCHEDULE.into_iter().enumerate() {
            let first_frame = modes[mode].frame_no + 1;
            for _ in 0..benchmark::SEGMENT {
                let sample = if let Some(diagnostics) = &mut diagnostics { diagnostics.frame(mode, &mut modes[mode])? }
                    else { modes[mode].frame()? };
                samples[mode].render_submit_us.push(micros(sample.render_submit));
                samples[mode].cpu_frame_us.push(micros(sample.frame));
                samples[mode].direct_us.push(sample.direct_us.unwrap_or_default());
                if mode == 2 {
                    let run = &modes[mode];
                    if run.profiler.frame(run.frame_no).is_some_and(|frame| {
                        frame.gpu_state == FrameGpuState::Dropped(GpuDropReason::SlotExhausted)
                    }) {
                        exhausted_frames.push(run.frame_no);
                    }
                }
            }
            if let Some(diagnostics) = &mut diagnostics {
                diagnostics.segment(round, segment, mode, first_frame, modes[mode].frame_no);
            }
        }
    }
    let measured = modes.each_ref().map(|mode| report::counters(&mode.profiler));
    let steady = measured.map(report::CounterSnapshot::traffic);
    let traffic = std::array::from_fn(|mode| steady[mode].since(initial[mode]));
    let (mut result, mut passed) = benchmark::evaluate(samples, traffic, hardware)?;
    let active_features = modes[1].gpu.device.features() == modes[2].gpu.device.features();
    let init_idle = initial[0].is_idle() && initial[1].is_idle();
    let complete_drops = traffic[2].dropped_slot_exhausted_frames == exhausted_frames.len() as u64;
    passed &= init_idle && active_features && complete_drops;
    if !passed { result["status"] = json!("failed"); }
    result["checks"]["matching_active_device_features"] = json!(active_features);
    result["checks"]["inactive_initialization_is_idle"] = json!(init_idle);
    result["checks"]["complete_slot_exhaustion_records"] = json!(complete_drops);
    result["slot_exhausted_frames"] = json!(exhausted_frames.into_iter().map(|frame_no| {
        json!({ "frame_no": frame_no, "reason": "SlotExhausted" })
    }).collect::<Vec<_>>());
    result["schema_version"] = json!(1);
    result["gpu_timing_mode"] = json!(report::timing_name(&modes[2].profiler));
    result["device_modes"] = json!(modes.each_ref().map(|mode| report::device(&mode.gpu)));
    result["initialization_and_warmup"] = json!(initial);
    for mode in &mut *modes { mode.finish()?; }
    result["final_mode_counters"] = json!(modes.each_ref().map(|mode| report::counters(&mode.profiler).json()));
    result["timestamp_outcome_checkpoints"] = json!({
        "warmup_end": warmup[2].json(), "measured_end": measured[2].json(),
        "after_drain_mode": report::timing_name(&modes[2].profiler)
    });
    if let Some(diagnostics) = diagnostics {
        let complete = diagnostics.attach(modes, &mut result);
        result["checks"]["complete_slot_trace"] = json!(complete);
        passed &= complete;
        if !complete { result["status"] = json!("failed"); }
    }
    crate::platformer_capture::write_json(path, &result)?;
    println!("GPU overhead benchmark {} ({})", path.display(), result["status"]);
    if passed { Ok(()) } else { Err(format!("GP-07 failed one or more overhead requirements: {}", path.display())) }
}

fn micros(duration: Duration) -> f64 { duration.as_secs_f64() * 1_000_000.0 }

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    fn script_app(source: &str) -> (me_project::StagingDir, App) {
        use me_asset::{AssetMeta, ImporterKind};
        use me_script::{ScriptComponents, ScriptSessionOptions, ScriptSlot};

        let project = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let script = "assets/ProfileFault.js";
        let path = project.path().join(script);
        std::fs::create_dir(path.parent().unwrap()).unwrap();
        std::fs::write(&path, source).unwrap();
        let meta = AssetMeta::for_path(script, ImporterKind::Script);
        meta.write(&path).unwrap();
        let mut app = App::new();
        app.add_plugin(me_app::CorePlugin).add_plugin(me_script::ScriptPlugin);
        app.world.spawn((me_ecs::LocalTransform::IDENTITY, ScriptComponents::from_slots(vec![ScriptSlot {
            slot_id: 7, script_path: script.into(), script_guid: Some(meta.guid), ..Default::default()
        }], 8)));
        me_script::begin_play_session(&mut app.world, ScriptSessionOptions::player(project.path(), None)).unwrap();
        (project, app)
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn profile_rejects_awake_fault_before_first_frame() {
        let (_project, mut app) = script_app(r#"export default { onAwake() { throw Error("startup boom"); } };"#);
        let error = check_script_faults(&mut app, "during session startup").unwrap_err();
        for expected in ["session startup", "RuntimeException", "hook=\"onAwake\"", "script_frame=0", "assets/ProfileFault.js", "slot=Some(7)", "startup boom"] {
            assert!(error.contains(expected), "missing {expected}: {error}");
        }
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn profile_ignores_error_logs_but_rejects_tick_fault() {
        let (_project, mut app) = script_app(r#"export default {
            onAwake(ctx) { ctx.log.error("ordinary diagnostic"); },
            onUpdate() { throw Error("update boom"); },
        };"#);
        check_script_faults(&mut app, "during session startup").unwrap();
        app.tick_fixed_once();
        let error = check_script_faults(&mut app, "before rendering frame 1").unwrap_err();
        for expected in ["before rendering frame 1", "RuntimeException", "hook=\"onUpdate\"", "script_frame=1", "assets/ProfileFault.js", "slot=Some(7)", "update boom"] {
            assert!(error.contains(expected), "missing {expected}: {error}");
        }
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn profile_rejects_teardown_faults_before_publishing_results() {
        for hook in ["onDisable", "onDestroy"] {
            let (_project, mut app) = script_app(&format!(r#"export default {{ {hook}() {{ throw Error("end boom"); }} }};"#));
            app.tick_fixed_once();
            check_script_faults(&mut app, "before teardown").unwrap();
            let error = finish_scripts(&mut app).unwrap_err();
            assert!(error.contains("during session teardown") && error.contains(hook) && error.contains("end boom"), "{error}");
            assert!(!app.world.get_non_send::<ScriptHost>().unwrap().enabled);
            check_script_faults(&mut app, "after teardown").unwrap();
        }
    }

    #[test]
    fn hud_submit_accepts_only_explicit_split_or_combined() {
        let options = Options::parse(["--gpu-profile-report", "hud.json", "--no-gpu-timestamps"].map(Into::into)).unwrap().unwrap();
        assert_eq!(HudSubmitMode::requested(None, &options), Ok(None));
        for (value, expected) in [("split", HudSubmitMode::Split), ("combined", HudSubmitMode::Combined)] {
            assert_eq!(HudSubmitMode::requested(Some(OsStr::new(value)), &options), Ok(Some(expected)));
            assert_eq!(expected.as_str(), value);
        }
        for value in ["", "1", "Combined", " combined"] {
            assert!(HudSubmitMode::requested(Some(OsStr::new(value)), &options).unwrap_err().contains("expects split or combined"));
        }
    }

    #[test]
    fn hud_submit_requires_offscreen_report_without_gpu_timestamps_or_overhead() {
        for args in [&[][..], &["--gpu-profile-report", "hud.json"], &["--gpu-profile-report", "hud.json", "--benchmark-overhead"]] {
            let options = Options::parse(args.iter().copied().map(Into::into)).unwrap().unwrap();
            assert_eq!(HudSubmitMode::requested(None, &options), Ok(None));
            for value in ["split", "combined"] {
                let error = HudSubmitMode::requested(Some(OsStr::new(value)), &options).unwrap_err();
                assert!(error.contains("requires native --gpu-profile-report"));
            }
        }
    }
}
