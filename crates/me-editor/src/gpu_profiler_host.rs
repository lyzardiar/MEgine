//! Selection of the live Editor submission and projection of shared readbacks.

use crate::{gpu_profiler_ui::{self as ui, Frame, Mode, Pass, Ready}, state::EditorState,
    tool_state::{ToolWindowState, frame_debugger_actions::Target}, theme_ext::pk};
use me_gpu::GpuDevice;
use me_render::{ExtractedScene, frame_debugger::TimestampUnavailable, gpu_profiler::{
    FrameGpuState, GpuDropReason, GpuFrameDisposition, GpuNotSampled, GpuPassCategory, GpuPassTiming,
    LiveGpuProfiler, LiveGpuTimingMode, LiveGpuTimingSink, ProfilerFrameSample, TargetViewport,
}};
use me_ui::PaintOutput;

pub(crate) type Draws<'a> = [(u32, &'a ExtractedScene, u32, u32)];

pub(crate) fn visible<'a>(draws: &Draws<'a>, paint: &PaintOutput, output: [u32; 2], id: u32) -> Option<(&'a ExtractedScene, [u32; 2])> {
    if !paint.viewports.iter().any(|slot| slot.view_id == id && crate::compositor::scissor(slot.rect, output).is_some()) { return None; }
    let &(_, scene, width, height) = draws.iter().find(|(view, _, w, h)| *view == id && *w > 0 && *h > 0)?;
    Some((scene, [width, height]))
}

fn select(requested: Target, game: bool, scene: bool) -> Target {
    if requested == Target::Game && !game && scene { Target::Scene } else { requested }
}

fn disposition(draw: bool, capture: bool, replay: bool) -> GpuFrameDisposition {
    if capture { GpuFrameDisposition::FrameDebuggerCapture }
    else if replay { GpuFrameDisposition::FrozenReplay }
    else if draw { GpuFrameDisposition::Draw }
    else { GpuFrameDisposition::NoTargetDraw }
}

pub(crate) struct Submission {
    target: Target,
    frame_no: u64,
    disposition: GpuFrameDisposition,
    open: bool,
    recording: bool,
}

pub(crate) fn prepare(state: &mut EditorState, generation: u64, draws: &Draws<'_>, paint: &PaintOutput, output: [u32; 2], capture: Option<u32>, replay: Option<u32>) -> Submission {
    let game = visible(draws, paint, output, 2).is_some();
    let scene = visible(draws, paint, output, 0).is_some();
    let requested = state.tools.gpu_profiler.requested;
    let target = select(requested, game, scene);
    let device_changed = state.tools.gpu_profiler.device_generation.replace(generation).is_some_and(|old| old != generation);
    if device_changed || state.tools.gpu_profiler.actual != target {
        ui::clear_visible_history(state);
        state.tools.live_gpu_profiler.set_target(shared_target(target));
        state.tools.gpu_profiler.actual = target;
    }
    state.tools.gpu_profiler.fallback = target != requested;
    let id = target.id();
    let disposition = disposition(if target == Target::Game { game } else { scene }, capture == Some(id), replay == Some(id));
    Submission { target, frame_no: state.tools.prof_frame_counter, disposition,
        open: state.dock.is_tab_present("profiler"), recording: state.profiler_recording }
}

fn shared_target(target: Target) -> TargetViewport {
    if target == Target::Game { TargetViewport::Game } else { TargetViewport::Scene }
}

pub(crate) fn begin<'a>(live: &'a mut LiveGpuProfiler, gpu: &GpuDevice, generation: u64, submission: Submission) -> (u32, Option<LiveGpuTimingSink<'a>>) {
    let id = submission.target.id();
    if !submission.open {
        if live.has_gpu_pool() || live.is_recording() { live.close(gpu); }
        return (id, None);
    }
    let target = shared_target(submission.target);
    live.set_recording(submission.recording);
    live.set_measure_cpu_overhead(true);
    let sink = live.begin_frame(gpu, submission.frame_no, generation, target, submission.disposition);
    (id, sink)
}

pub(crate) fn sync(tools: &mut ToolWindowState, gpu: &GpuDevice) {
    let live = &tools.live_gpu_profiler;
    let view = &mut tools.gpu_profiler;
    match live.timing_mode() {
        Some(LiveGpuTimingMode::Hardware { timestamp_period_ns, supports_compute_timestamps }) => {
            view.mode = Mode::Hardware;
            view.period_ns = timestamp_period_ns;
            view.compute = supports_compute_timestamps;
        }
        Some(LiveGpuTimingMode::Unsupported { reason }) => {
            view.mode = if reason == TimestampUnavailable::DisabledByFlag { Mode::Disabled } else { Mode::Unsupported };
            view.compute = false;
            view.period_ns = 0.0;
            if view.adapter.is_empty() { view.adapter = format!("{} ({:?})", gpu.caps.adapter_name, gpu.caps.backend); }
        }
        None => {}
    }
    view.late = live.counters().late_discarded_frames;
    view.overhead_us = live.cpu_overhead_us().unwrap_or(0.0).round() as u64;
    for sample in live.frames() {
        let frame = sample.identity.frame_no;
        match view.frames.get(&frame) {
            None => view.record(frame, project(sample)),
            Some(Frame::Pending) if sample.gpu_state != FrameGpuState::Pending => { view.complete(view.epoch, frame, project(sample)); }
            _ => {}
        }
    }
}

fn project(sample: &ProfilerFrameSample) -> Frame {
    match sample.gpu_state {
        FrameGpuState::Pending => Frame::Pending,
        FrameGpuState::NotSampled(reason) => Frame::NotSampled(match reason {
            GpuNotSampled::NoTargetDraw => "NoTargetDraw",
            GpuNotSampled::FrameDebuggerCapture => "FrameDebuggerCapture",
        }),
        FrameGpuState::Dropped(reason) => Frame::Dropped(match reason {
            GpuDropReason::SlotExhausted => "SlotExhausted",
            GpuDropReason::ReadbackAborted => "ReadbackAborted",
            GpuDropReason::AnomalousCounterDelta => "AnomalousCounterDelta",
        }),
        FrameGpuState::Ready(report) => {
            // A cold readback can return zero-filled query slots. A measured pass
            // with equal nonzero endpoints is still a valid sub-tick interval.
            if sample.passes.iter().any(|pass| matches!(pass.timing, GpuPassTiming::Measured { start_tick: 0, end_tick: 0, .. }))
                || !sample.passes.is_empty() && report.gpu_frame_span_ms == Some(0.0)
            {
                return Frame::Dropped("AnomalousCounterDelta");
            }
            let anchor = sample.passes.iter().find_map(|pass| match pass.timing {
                GpuPassTiming::Measured { start_tick, .. } => Some(start_tick), _ => None,
            }).unwrap_or(0);
            let offset = |start: u64| start.wrapping_sub(anchor) as i64;
            let origin = sample.passes.iter().filter_map(|pass| match pass.timing {
                GpuPassTiming::Measured { start_tick, .. } => Some(offset(start_tick)), _ => None,
            }).min().unwrap_or(0);
            let scale = f64::from(report.timestamp_period_ns) / 1_000_000.0;
            let mut passes: Vec<_> = sample.passes.iter().map(|pass| {
                let (interval_ms, reason) = match pass.timing {
                    GpuPassTiming::Measured { start_tick, gpu_ms, .. } => {
                        let start = (i128::from(offset(start_tick)) - i128::from(origin)) as f64 * scale;
                        (Some([start, start + gpu_ms]), None)
                    }
                    GpuPassTiming::UnsupportedOnBackend => (None, Some("Unsupported on Backend")),
                    GpuPassTiming::Truncated => (None, Some("Untimed (>128 cap)")),
                    _ => (None, Some("N/A")),
                };
                Pass { label: pass.label.as_str().into(), compute: pass.category == GpuPassCategory::ComputeVfx,
                    ms: pass.gpu_ms(), interval_ms, reason, tint: tint(pass.category, pass.label.as_str()) }
            }).collect();
            passes.extend(sample.culled_nodes.iter().map(|name| Pass { label: name.as_str().into(), compute: false,
                ms: None, interval_ms: None, reason: Some("Culled (0 queries)"), tint: pk::DIM }));
            Frame::Ready(Ready { span_ms: report.gpu_frame_span_ms, sum_ms: report.gpu_pass_sum_ms,
                envelope_ms: report.gpu_envelope_span_ms, bubble_ms: report.gpu_bubble_ms,
                truncated: report.truncated_passes as usize, culled: sample.culled_passes, passes })
        }
    }
}

fn tint(category: GpuPassCategory, label: &str) -> [f32; 4] {
    if matches!(label, "pixel_perfect_upscale" | "srgb_world_resolve") { return pk::INFO; }
    match category {
        GpuPassCategory::Shadow3D => [0.557, 0.486, 0.765, 1.0],
        GpuPassCategory::Opaque3D => [0.220, 0.741, 0.973, 1.0],
        GpuPassCategory::PostFx3D => pk::IC_MESH,
        GpuPassCategory::ComputeVfx => pk::WARN,
        GpuPassCategory::Light2D => pk::IC_LIGHT,
        GpuPassCategory::World2D => pk::IC_PHYSICS,
        GpuPassCategory::GizmoOverlay | GpuPassCategory::CanvasUi => pk::PINK,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_profiler_handoff_tracks_actual_capture_and_fallback() {
        assert_eq!(select(Target::Game, true, true).id(), Target::Game.id());
        assert_eq!(select(Target::Game, false, true).id(), Target::Scene.id());
        assert_eq!(select(Target::Game, false, false).id(), Target::Game.id());
        assert_eq!(select(Target::Scene, true, false).id(), Target::Scene.id());
        assert_eq!(disposition(true, true, true), GpuFrameDisposition::FrameDebuggerCapture);
        assert_eq!(disposition(true, false, true), GpuFrameDisposition::FrozenReplay);
        assert_eq!(disposition(false, false, false), GpuFrameDisposition::NoTargetDraw);
        assert_eq!(disposition(true, false, false), GpuFrameDisposition::Draw);
    }

    use crate::compositor::{EditorCompositor, ViewportOverlayConfig};
    use me_gpu::{GpuDeviceConfig, OffscreenCaptureTarget};
    use me_ui::{UiRect, ViewportSlotRect};
    use std::sync::Arc;

    struct Offscreen {
        gpu: Arc<GpuDevice>,
        compositor: EditorCompositor,
        output: OffscreenCaptureTarget,
        state: EditorState,
        scene: ExtractedScene,
    }

    impl Offscreen {
        fn new(disabled: bool, unsupported: bool) -> Self {
            let mut gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true,
                disable_timestamp_query: disabled, ..Default::default() }).expect("headless GPU adapter");
            if unsupported { Arc::get_mut(&mut gpu).unwrap().caps.supports_timestamp_query = false; }
            let output = OffscreenCaptureTarget::new(&gpu, 880, 640);
            let compositor = EditorCompositor::new(Arc::clone(&gpu), output.format);
            let mut state = EditorState::default();
            state.open_dock_panel("profiler", "Profiler", &["project"]);
            state.profiler_recording = true;
            let mut scene = ExtractedScene::default();
            scene.camera.projection = me_render::CameraProjection::Orthographic;
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            Self { gpu, compositor, output, state, scene }
        }

        fn frame(&mut self, no: u64, game_visible: bool, shell_w: u32) {
            let shell_h = if shell_w == 880 { 640 } else { 900 };
            let output = (shell_w != 880).then(|| OffscreenCaptureTarget::new(&self.gpu, shell_w, shell_h));
            let output = output.as_ref().unwrap_or(&self.output);
            let rt = UiRect { x: 0.0, y: 0.0, width: 400.0, height: 228.0 };
            let mut viewports = vec![ViewportSlotRect { view_id: 0, rect: rt }];
            if game_visible { viewports.push(ViewportSlotRect { view_id: 2, rect: UiRect { x: 420.0, ..rt } }); }
            let draws = [(0, &self.scene, 1280, 720), (2, &self.scene, 1280, 720)];
            let paint = PaintOutput { viewports, ..Default::default() };
            self.state.tools.prof_frame_counter = no;
            self.compositor.render_frame_with_debugger(&draws, ViewportOverlayConfig::default(), &mut self.state, &paint, &output.view, [shell_w, shell_h]);
            output.readback_rgba8(&self.gpu).expect("offscreen queue drained for deterministic test");
        }

        fn live(&self) -> &LiveGpuProfiler { &self.state.tools.live_gpu_profiler }
    }

    #[test]
    fn gpu_profiler_compositor_capture_yields_then_resumes_and_switches_epoch() {
        let mut host = Offscreen::new(false, false);
        assert!(host.gpu.caps.supports_timestamp_query, "hardware timestamp coverage requires a timestamp-capable headless adapter");
        // Prime timestamp queries before checking steady-state capture and replay.
        host.frame(0, true, 880);
        host.frame(1, true, 880);
        host.frame(2, true, 1600);
        host.frame(3, true, 880);
        let labels = |live: &LiveGpuProfiler, no| {
            let frame = live.frame(no).unwrap();
            assert!(matches!(frame.gpu_state, FrameGpuState::Ready(report) if report.gpu_frame_span_ms.is_some()), "frame {no}: {:?}, counters: {:?}", frame.gpu_state, live.counters());
            assert_eq!(frame.identity.target, TargetViewport::Game);
            frame.passes.iter().map(|pass| pass.label.as_str().to_owned()).collect::<Vec<_>>()
        };
        let before = labels(host.live(), 1);
        assert!(!before.is_empty());
        assert_eq!(before, labels(host.live(), 2));
        assert!(before.iter().all(|label| !label.contains("me-editor") && !label.contains("blit")), "{before:?}");

        host.state.arm_frame_debugger();
        let writes = host.live().counters().io.query_writes_encoded;
        host.frame(4, true, 880);
        assert_eq!(host.live().frame(4).unwrap().gpu_state, FrameGpuState::NotSampled(GpuNotSampled::FrameDebuggerCapture));
        host.frame(5, true, 880);
        assert!(host.live().frame(5).is_none());
        assert_eq!(host.live().counters().io.query_writes_encoded, writes);
        host.state.close_frame_debugger(None);
        host.frame(6, true, 880);
        host.frame(7, true, 880);
        assert_eq!(before, labels(host.live(), 6));

        let epoch = host.live().epoch();
        host.frame(8, false, 880);
        assert_eq!(host.live().target(), TargetViewport::Scene);
        assert_eq!(host.live().epoch(), epoch + 1);
        assert!(host.state.tools.gpu_profiler.fallback);
        assert!(host.live().frame(7).is_none());
        assert!(host.state.tools.gpu_profiler.frames.get(&7).is_none());
        assert!(host.live().counters().late_discarded_frames > 0);
        host.state.profiler_recording = false;
        let writes = host.live().counters().io.query_writes_encoded;
        for no in 9..=12 { host.frame(no, false, 880); }
        assert_eq!(host.live().in_flight_count(), 0);
        assert_eq!(host.live().counters().io.query_writes_encoded, writes);
        println!("GPU-UE-05/06 compositor 880x640 / 1600x900 (Game 1280x720): {before:?}; Frame #4 NotSampled; replay omitted; #6 resumed; one epoch change; paused writes=0");
    }

    #[test]
    fn gpu_profiler_compositor_disabled_and_unsupported_allocate_nothing() {
        for (disabled, unsupported, mode) in [(true, false, Mode::Disabled), (false, true, Mode::Unsupported)] {
            let mut host = Offscreen::new(disabled, unsupported);
            host.frame(1, true, 880);
            host.frame(2, true, 880);
            assert_eq!(host.state.tools.gpu_profiler.mode, mode);
            assert!(!host.live().has_gpu_pool());
            assert_eq!(host.live().counters().io, Default::default());
            assert!(host.live().frame(1).is_none());
            println!("GPU-UE-08 compositor {mode:?}: zero allocation, writes, resolve, copy, map, poll");
        }
    }

    #[test]
    fn gpu_profiler_compute_only_gate_keeps_render_query_writes() {
        use me_gpu::wgpu;
        use me_render::pbr_pipeline::frame_debug_3d::FrameDebug3d;
        let mut host = Offscreen::new(false, false);
        let live = &mut host.state.tools.live_gpu_profiler;
        live.set_recording(true);
        live.set_compute_timestamps_supported(false);
        let mut sink = live.begin_frame(&host.gpu, 1, 1, TargetViewport::Game, GpuFrameDisposition::Draw).unwrap();
        let mut encoder = host.gpu.device.create_command_encoder(&Default::default());
        sink.begin_submit("compute-only-capability-check");
        let timestamp_writes = sink.begin_compute_pass("particle_compute_2d");
        assert!(timestamp_writes.is_none());
        drop(encoder.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("particle_compute_2d"), timestamp_writes }));
        sink.end_submit(&mut encoder);
        host.gpu.queue.submit([encoder.finish()]);
        let target = me_render::FrameTarget { color: &host.output.view, depth: None, size: [880, 640], format: host.output.format };
        let canvas = me_render::CanvasDraw { primitives: &[], glyph_atlas: None };
        host.compositor.scene_renderer.render_frame_with_live_gpu_timings(&host.scene, target, canvas, me_render::Lighting2DPreview::Enabled, &mut sink);
        sink.finish(&host.gpu);
        host.output.readback_rgba8(&host.gpu).unwrap();
        live.tick(&host.gpu, 2, 1);
        let frame = live.frame(1).unwrap();
        assert!(frame.passes.iter().any(|pass| pass.category == GpuPassCategory::ComputeVfx && pass.timing == GpuPassTiming::UnsupportedOnBackend));
        assert!(live.counters().io.query_writes_encoded >= 2);
        // The clear-only fixture exercises query encoding. The CLI probe
        // verifies accepted Render timings with world and Canvas draw work.
    }
}
