//! Selection of the live Editor submission and projection of shared readbacks.

use crate::{gpu_profiler_ui::{Frame, Mode, Pass, Ready, View}, state::EditorState,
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

fn session_open(state: &EditorState) -> bool {
    !state.frame_timing.profiler_start_pending && state.dock.is_tab_present("profiler")
}

pub(crate) fn prepare(state: &mut EditorState, generation: u64, draws: &Draws<'_>, paint: &PaintOutput, output: [u32; 2], capture: Option<u32>, replay: Option<u32>) -> Submission {
    crate::tool_state::remote_profiler_client::poll(state);
    let remote_active = state.tools.remote_profiler.is_connected();
    let game = visible(draws, paint, output, 2).is_some();
    let scene = visible(draws, paint, output, 0).is_some();
    let requested = state.tools.gpu_profiler.requested;
    let target = select(requested, game, scene);
    let device_changed = state.tools.gpu_profiler.device_generation.replace(generation).is_some_and(|old| old != generation);
    if device_changed {
        // The GPU ring cannot finish readbacks from the old device.
        state.tools.gpu_profiler.discard_pending();
        state.tools.gpu_profiler.adapter.clear();
    }
    state.tools.gpu_profiler.actual = target;
    state.tools.gpu_profiler.fallback = target != requested;
    let id = target.id();
    let disposition = disposition(if target == Target::Game { game } else { scene }, capture == Some(id), replay == Some(id));
    Submission { target, frame_no: state.tools.prof_frame_counter, disposition,
        open: !remote_active && session_open(state), recording: !remote_active && state.frame_timing.profiler_recording }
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
    live.set_target_preserving_history(target);
    live.set_recording(submission.recording);
    live.set_measure_cpu_overhead(true);
    let sink = live.begin_frame(gpu, submission.frame_no, generation, target, submission.disposition);
    (id, sink)
}

pub(crate) fn poll_idle(state: &mut EditorState, gpu: &GpuDevice) -> bool {
    let remote_changed = crate::tool_state::remote_profiler_client::poll(state);
    if state.tools.remote_profiler.is_connected() {
        let live = &mut state.tools.live_gpu_profiler;
        if live.has_gpu_pool() || live.is_recording() { live.close(gpu); }
        return remote_changed;
    }
    let open = session_open(state);
    let tools = &mut state.tools;
    let live = &mut tools.live_gpu_profiler;
    if !open {
        if !live.has_gpu_pool() && !live.is_recording() { return remote_changed; }
        live.close(gpu);
    } else {
        let Some(generation) = tools.gpu_profiler.device_generation else { return remote_changed };
        live.set_recording(state.frame_timing.profiler_recording);
        if live.in_flight_count() == 0 { return remote_changed; }
        // Readbacks are harvested at most once per host frame. Idle ticks submit no samples.
        let frame_no = tools.prof_frame_counter;
        tools.prof_frame_counter += 1;
        live.tick(gpu, frame_no, generation);
    }
    sync(tools, gpu) || remote_changed
}

pub(crate) fn sync(tools: &mut ToolWindowState, gpu: &GpuDevice) -> bool {
    if tools.remote_profiler.is_connected() { return false; }
    let live = &tools.live_gpu_profiler;
    let view = &mut tools.gpu_profiler;
    let before = (view.mode, view.late);
    let overhead_us = view.overhead_us;
    let mut changed = false;
    match live.timing_mode() {
        Some(LiveGpuTimingMode::Hardware { .. }) => { view.mode = Mode::Hardware; }
        Some(LiveGpuTimingMode::Unsupported { reason }) => {
            view.mode = if reason == TimestampUnavailable::DisabledByFlag { Mode::Disabled } else { Mode::Unsupported };
            if view.adapter.is_empty() {
                view.adapter = format!("{} ({:?})", gpu.caps.adapter_name, gpu.caps.backend);
                changed = true;
            }
        }
        None => {}
    }
    view.late = live.counters().late_discarded_frames;
    view.overhead_us = live.cpu_overhead_us().unwrap_or(0.0).round() as u64;
    let oldest = tools.prof_frames.front().map_or(0, |sample| sample.frame_no);
    let frames_changed = sync_frames(view, oldest, live.epoch(), live.frames(), |frame| live.frame(frame));
    frames_changed || changed || before != (view.mode, view.late) || (view.gpu_tab && overhead_us != view.overhead_us)
}

#[derive(Default)]
pub(crate) struct FrameSync {
    epoch: Option<u64>,
    newest: Option<u64>,
    pending: Vec<u64>,
}

fn sync_frames<'a>(view: &mut View, oldest: u64, epoch: u64, frames: impl DoubleEndedIterator<Item = &'a ProfilerFrameSample>, lookup: impl Fn(u64) -> Option<&'a ProfilerFrameSample>) -> bool {
    let mut progress = std::mem::take(&mut view.live_sync);
    if progress.epoch != Some(epoch) {
        progress.epoch = Some(epoch);
        progress.newest = None;
        progress.pending.clear();
    }

    let mut changed = false;
    // The history is appended by frame number. Only in-flight rows can change after insertion.
    progress.pending.retain(|&frame| {
        if frame < oldest { return false; }
        let Some(sample) = lookup(frame) else { return false };
        if sample.gpu_state == FrameGpuState::Pending { return true; }
        if matches!(view.frame(frame), Some(Frame::Pending)) { changed |= view.complete(view.epoch, frame, project(sample)); }
        false
    });
    let newest = progress.newest;
    for sample in frames.rev().take_while(|sample| sample.identity.frame_no >= oldest && newest.is_none_or(|seen| sample.identity.frame_no > seen)) {
        let frame = sample.identity.frame_no;
        progress.newest = progress.newest.max(Some(frame));
        let pending = sample.gpu_state == FrameGpuState::Pending;
        match view.frame(frame) {
            None => {
                let target = if sample.identity.target == TargetViewport::Scene { Target::Scene } else { Target::Game };
                view.record(frame, target, project(sample));
                changed |= view.frame(frame).is_some();
            }
            Some(Frame::Pending) if !pending => { changed |= view.complete(view.epoch, frame, project(sample)); }
            _ => {}
        }
        if pending && matches!(view.frame(frame), Some(Frame::Pending)) { progress.pending.push(frame); }
    }
    view.live_sync = progress;
    changed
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
    fn native_profiler_defers_hidden_cpu_and_gpu_capture_and_preserves_pause() {
        let mut state = EditorState::default();
        let mut app = me_app::App::new();
        state.open_dock_panel("profiler", "Profiler", &["project", "console"]);
        state.open_dock_panel("project", "Project", &["profiler", "console"]);
        assert!(!crate::dock_host::panel_visible(&state, "profiler"));
        state.defer_profiler_start();
        let submission = |state: &mut EditorState| prepare(state, 0, &[], &PaintOutput::default(), [800, 600], None, None);
        let hidden = submission(&mut state);
        assert!(!hidden.open && !hidden.recording);
        state.record_frame_timing(1.0, 16.0);
        assert!(state.frame_timing.samples.is_empty());

        crate::control_actions::handle_unity_command("Win_Profiler", &mut state, &mut app, None);
        assert!(crate::dock_host::panel_visible(&state, "profiler"));
        assert!(state.frame_timing.profiler_start_pending);
        let not_drawn = submission(&mut state);
        assert!(!not_drawn.open && !not_drawn.recording);
        state.start_pending_profiler(true);
        state.open_dock_panel("project", "Project", &["profiler", "console"]);
        let switched = submission(&mut state);
        assert!(switched.open && switched.recording);
        state.record_frame_timing(2.0, 16.0);
        assert_eq!(state.frame_timing.samples.back(), Some(&2.0));

        state.tools.prof_frames.push_back(crate::tool_state::ProfilerFrameSample::new(3, Default::default(), Default::default()));
        for action in ["ProfRecordBtn", "ProfCpuBar_3"] {
            crate::control_actions::handle_unity_command("Win_Profiler", &mut state, &mut app, None);
            crate::gpu_profiler_ui::command("ProfCurrentBtn", &mut state);
            assert!(crate::gpu_profiler_ui::command(action, &mut state));
            let selected = state.tools.prof_selected_frame_no;
            assert_eq!(selected, (action == "ProfCpuBar_3").then_some(3));
            state.open_dock_panel("project", "Project", &["profiler", "console"]);
            let (path, index) = state.dock.tab_location("profiler").unwrap();
            assert!(state.dock.close_tab(&path, index).is_some());
            crate::control_actions::handle_unity_command("Win_Profiler", &mut state, &mut app, None);
            let paused = submission(&mut state);
            assert!(paused.open && !paused.recording);
            assert_eq!(state.tools.prof_selected_frame_no, selected);
        }
    }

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

    fn sample(frame_no: u64, session_epoch: u64, device_generation: u64, gpu_state: FrameGpuState) -> ProfilerFrameSample {
        ProfilerFrameSample { identity: me_render::gpu_profiler::GpuFrameIdentity { frame_no, session_epoch, device_generation, target: TargetViewport::Game },
            gpu_state, passes: Vec::new(), culled_passes: 0, culled_nodes: Vec::new() }
    }

    #[test]
    fn gpu_profiler_sync_handles_out_of_order_readbacks_without_rescanning_history() {
        let mut view = View::default();
        let skipped = FrameGpuState::NotSampled(GpuNotSampled::NoTargetDraw);
        let mut frames = (1..=300).map(|frame| sample(frame, 0, 1, skipped)).collect::<Vec<_>>();
        frames[0].gpu_state = FrameGpuState::Pending;
        frames[298].gpu_state = FrameGpuState::Pending;
        frames[298].identity.target = TargetViewport::Scene;
        let inspected = std::cell::Cell::new(0);
        let sync = |view: &mut View, frames: &[ProfilerFrameSample]| {
            inspected.set(0);
            let changed = sync_frames(view, 1, 0, frames.iter().inspect(|_| inspected.set(inspected.get() + 1)), |frame| frames.get(frame as usize - 1));
            (changed, inspected.get())
        };

        assert_eq!(sync(&mut view, &frames), (true, 300));
        assert_eq!(sync(&mut view, &frames), (false, 1));
        frames[298].gpu_state = FrameGpuState::Ready(Default::default());
        assert_eq!(sync(&mut view, &frames), (true, 1));
        assert!(matches!(view.frame(1), Some(Frame::Pending)));
        assert!(matches!(view.frame(299), Some(Frame::Ready(_))));
        assert_eq!(view.frame_target(299), Some(Target::Scene));

        frames[0].gpu_state = FrameGpuState::Dropped(GpuDropReason::ReadbackAborted);
        assert_eq!(sync(&mut view, &frames), (true, 1));
        assert!(matches!(view.frame(1), Some(Frame::Dropped("ReadbackAborted"))));
        frames.push(sample(301, 0, 1, skipped));
        assert_eq!(sync(&mut view, &frames), (true, 2));
        assert!(matches!(view.frame(301), Some(Frame::NotSampled("NoTargetDraw"))));
    }

    #[test]
    fn gpu_profiler_sync_resets_on_device_epoch_and_view_clear() {
        let mut view = View::default();
        let old = sample(20, 0, 1, FrameGpuState::Pending);
        assert!(sync_frames(&mut view, 0, 0, std::iter::once(&old), |_| None));
        assert!(matches!(view.frame(20), Some(Frame::Pending)));

        view.discard_pending();
        let new = sample(1, 1, 2, FrameGpuState::Ready(Default::default()));
        assert!(sync_frames(&mut view, 0, 1, std::iter::once(&new), |_| None));
        assert!(matches!(view.frame(20), Some(Frame::Dropped("ReadbackAborted"))));
        assert!(matches!(view.frame(1), Some(Frame::Ready(_))));
        assert!(!sync_frames(&mut view, 0, 1, std::iter::once(&new), |_| None));

        view.clear();
        assert!(sync_frames(&mut view, 0, 1, std::iter::once(&new), |_| None));
        assert!(view.frame(20).is_none());
        assert!(matches!(view.frame(1), Some(Frame::Ready(_))));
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
            state.frame_timing.profiler_recording = true;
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
    fn gpu_profiler_compositor_capture_yields_then_resumes_and_keeps_target_history() {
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
        assert_eq!(host.live().epoch(), epoch);
        assert!(host.state.tools.gpu_profiler.fallback);
        assert_eq!(host.live().frame(7).unwrap().identity.target, TargetViewport::Game);
        assert_eq!(host.state.tools.gpu_profiler.frame_target(7), Some(Target::Game));
        assert_eq!(host.state.tools.gpu_profiler.frame_target(8), Some(Target::Scene));
        host.state.frame_timing.profiler_recording = false;
        let writes = host.live().counters().io.query_writes_encoded;
        for no in 9..=12 { host.frame(no, false, 880); }
        assert_eq!(host.live().in_flight_count(), 0);
        assert_eq!(host.live().counters().io.query_writes_encoded, writes);
        println!("GPU-UE-05/06 compositor 880x640 / 1600x900 (Game 1280x720): {before:?}; Frame #4 NotSampled; replay omitted; #6 resumed; history retained across target switch; paused writes=0");
    }

    #[test]
    fn gpu_profiler_idle_poll_finishes_paused_frame_without_an_extra_submission() {
        let mut host = Offscreen::new(false, false);
        host.frame(1, true, 880);
        host.frame(2, true, 880);
        host.state.tools.prof_frame_counter = 3;
        host.state.frame_timing.profiler_recording = false;
        let writes = host.live().counters().io.query_writes_encoded;
        assert!(matches!(host.state.tools.gpu_profiler.frame(2), Some(Frame::Pending)));
        assert!(!host.state.tools.gpu_profiler.gpu_tab);
        assert!(poll_idle(&mut host.state, &host.gpu));
        assert!(matches!(host.state.tools.gpu_profiler.frame(2), Some(Frame::Ready(_))));
        assert_eq!(host.live().in_flight_count(), 0);
        assert!(!poll_idle(&mut host.state, &host.gpu));
        assert_eq!(host.state.tools.prof_frame_counter, 4);
        assert!(host.live().frame(3).is_none());
        assert_eq!(host.live().counters().io.query_writes_encoded, writes);

        let tools = &mut host.state.tools;
        let overhead_us = tools.gpu_profiler.overhead_us;
        tools.gpu_profiler.overhead_us = u64::MAX;
        assert!(!sync(tools, &host.gpu));
        assert_eq!(tools.gpu_profiler.overhead_us, overhead_us);
        tools.gpu_profiler.gpu_tab = true;
        tools.gpu_profiler.overhead_us = u64::MAX;
        assert!(sync(tools, &host.gpu));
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
