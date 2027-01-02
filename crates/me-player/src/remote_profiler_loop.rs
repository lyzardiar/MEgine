//! Window render-loop integration for `me-player`'s optional remote Profiler server.

use crate::canvas::PlayerCanvas;
use crate::native_canvas::NativeCanvasInput;
use crate::presentation::Presentation;
use crate::remote_profiler::{
    PendingFrameEmitter, RemoteProfilerServer, ThrottledMemorySampler, collect_counters, make_hello,
};
use me_app::App;
use me_base::remote_profiler::{RemoteGpuFrame, RemoteProfilerFrame};
use me_gpu::{GpuDevice, NativeWindowCapture, wgpu};
use me_render::gpu_profiler::{LiveGpuProfiler, TargetViewport};
use me_render::{ExtractedScene, FrameTarget};
use me_script::frame_pacing_api::FramePacingRuntime;
use std::path::Path;
use std::time::Instant;
use winit::window::Window;

/// Outcome of a single `RedrawRequested` frame step.
pub(crate) enum RedrawOutcome {
    Suspended,
    Skipped,
    Presented,
}

/// Per-frame CPU stage timer active only while a remote Profiler client is recording.
pub(crate) struct FrameTimer {
    frame_no: u64,
    stage_mark: Instant,
    cpu_stages: [Option<f32>; 6],
}

impl FrameTimer {
    pub(crate) fn mark(&mut self, stage: usize, end: Instant) {
        self.cpu_stages[stage] = Some(end.duration_since(self.stage_mark).as_secs_f32() * 1000.0);
        self.stage_mark = end;
    }

    pub(crate) fn mark_pair(&mut self, first: usize, second: usize, end: Instant) {
        self.mark(first, end);
        self.mark(second, end);
    }
}

/// Owns the optional remote Profiler listener, GPU timestamp ring, and memory throttle state.
pub(crate) struct RemoteProfilerLoop {
    listen: Option<String>,
    server: Option<RemoteProfilerServer>,
    live_gpu: Option<LiveGpuProfiler>,
    mem_sampler: ThrottledMemorySampler,
    pending: PendingFrameEmitter,
    frame_no: u64,
    last_session_id: u64,
    consecutive_lost: u32,
}

impl RemoteProfilerLoop {
    pub(crate) fn new(listen: Option<String>) -> Self {
        Self {
            listen,
            server: None,
            live_gpu: None,
            mem_sampler: ThrottledMemorySampler::default(),
            pending: PendingFrameEmitter::default(),
            frame_no: 1,
            last_session_id: 0,
            consecutive_lost: 0,
        }
    }

    /// Bind the TCP listener once the window's `GpuDevice` is available.
    pub(crate) fn bind(&mut self, gpu: &GpuDevice, legacy_scene: Option<&Path>) {
        let Some(addr) = self.listen.as_deref() else { return; };
        let target_name = legacy_scene
            .and_then(Path::file_name)
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("me-player");
        let hello = make_hello(gpu, target_name);
        match RemoteProfilerServer::bind(addr, hello) {
            Ok(server) => {
                tracing::info!(addr = %server.local_addr(), "Remote profiler server listening");
                self.server = Some(server);
            }
            Err(err) => tracing::warn!(addr, %err, "Failed to bind remote profiler listener"),
        }
    }

    /// Start timing a frame when active; otherwise release idle profiler state with zero overhead.
    pub(crate) fn begin_frame(&mut self, gpu: &GpuDevice, start: Instant) -> Option<FrameTimer> {
        let session_id = self.server.as_ref().map_or(0, RemoteProfilerServer::session_id);
        if session_id != self.last_session_id {
            self.last_session_id = session_id;
            self.pending.clear();
            self.mem_sampler.reset();
        }
        let active = self.server.as_ref().is_some_and(RemoteProfilerServer::is_active);
        if !active {
            self.pending.clear();
            self.mem_sampler.reset();
            if let Some(live) = &mut self.live_gpu
                && (live.has_gpu_pool() || live.is_recording())
            {
                live.close(gpu);
            }
            return None;
        }
        let frame_no = self.frame_no;
        self.frame_no = self.frame_no.wrapping_add(1);
        Some(FrameTimer { frame_no, stage_mark: start, cpu_stages: [None; 6] })
    }

    /// Run one full redraw step (update, UI, surface config, acquire, render, present, emit).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn step_redraw(
        &mut self,
        window: &Window,
        gpu: &GpuDevice,
        surface: &wgpu::Surface<'static>,
        cfg: &mut wgpu::SurfaceConfiguration,
        presentation: &mut Presentation,
        canvas: &mut PlayerCanvas,
        canvas_input: &mut NativeCanvasInput,
        #[cfg(windows)] screen_reader: Option<&mut crate::native_screen_reader::WindowScreenReader>,
        app: &mut App,
        vsync_mode: wgpu::PresentMode,
        capture: Option<&mut NativeWindowCapture>,
        now: Instant,
        delta: f32,
    ) -> Result<RedrawOutcome, String> {
        let delta = crate::window_app::sanitize_frame_delta(delta);
        let mut prof_timer = self.begin_frame(gpu, now);
        if presentation.advance_scene(app)? {
            canvas.refresh(app);
        }
        presentation.tick_splash(delta);
        #[cfg(windows)]
        let mut reader = screen_reader;
        canvas_input.flush_frame(window, canvas, app, delta, |_runtime, _world| {
            #[cfg(windows)]
            if let Some(reader) = reader.as_mut() {
                reader.dispatch_pending(window, _runtime, _world);
            }
        })?;
        if let Some(t) = prof_timer.as_mut() {
            t.mark(0, Instant::now());
        }
        if window.is_minimized() == Some(true) {
            #[cfg(windows)]
            if let Some(reader) = reader.as_mut() {
                reader.suspend_view();
            }
            return Ok(RedrawOutcome::Suspended);
        }
        let [width, height] = canvas.target_size();
        if width == 0 || height == 0 {
            return Ok(RedrawOutcome::Suspended);
        }
        let mode = if app.world.resource::<FramePacingRuntime>().0.vsync {
            vsync_mode
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        if [cfg.width, cfg.height] != [width, height] || cfg.present_mode != mode {
            cfg.width = width;
            cfg.height = height;
            cfg.present_mode = mode;
            crate::native_surface::configure(gpu, surface, cfg);
        }
        canvas.tick(app, delta, |app| { presentation.sync_canvas_mask_assets(app); });
        if let Err(error) = crate::action_input::flush(&mut app.world) {
            tracing::warn!("{error}");
        }
        #[cfg(windows)]
        if let Some(reader) = reader.as_mut() {
            reader.publish(window, app);
        }
        canvas.report_focus(app);
        canvas_input.sync_window(window, app);
        if let Some(t) = prof_timer.as_mut() {
            t.mark_pair(1, 2, Instant::now());
        }
        let presented = self.acquire_render_present(
            prof_timer.as_mut(), app, gpu, surface, cfg, presentation, capture,
        )?;
        Ok(if presented { RedrawOutcome::Presented } else { RedrawOutcome::Skipped })
    }

    /// Acquire the swapchain texture, render (profiled when active), capture, present, and emit.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn acquire_render_present(
        &mut self,
        timer: Option<&mut FrameTimer>,
        app: &mut App,
        gpu: &GpuDevice,
        surface: &wgpu::Surface<'static>,
        cfg: &wgpu::SurfaceConfiguration,
        presentation: &mut Presentation,
        capture: Option<&mut NativeWindowCapture>,
    ) -> Result<bool, String> {
        let (frame_opt, reconfigure) = match crate::native_surface::acquire(gpu, surface) {
            wgpu::CurrentSurfaceTexture::Success(f) => {
                self.consecutive_lost = 0;
                (Some(f), false)
            }
            wgpu::CurrentSurfaceTexture::Suboptimal(f) => {
                self.consecutive_lost = 0;
                (Some(f), true)
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                crate::native_surface::configure(gpu, surface, cfg);
                (None, false)
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                self.consecutive_lost = self.consecutive_lost.saturating_add(1);
                if self.consecutive_lost >= 8 {
                    return Err("surface lost repeatedly".into());
                }
                crate::native_surface::configure(gpu, surface, cfg);
                (None, false)
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => (None, false),
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("surface validation failed".to_owned());
            }
        };
        let mut timer = timer;
        if let Some(t) = timer.as_deref_mut() {
            t.mark(3, Instant::now());
        }
        let Some(frame) = frame_opt else {
            return Ok(false);
        };
        let view = frame.texture.create_view(&Default::default());
        let mut rendered_profiled = false;
        if let Some(t) = timer.as_deref() {
            let live = self.live_gpu.get_or_insert_with(LiveGpuProfiler::new);
            live.set_recording(true);
            if let Some(mut sink) = live.begin_prepared_draw(gpu, t.frame_no, 1, TargetViewport::Player) {
                let target = FrameTarget { color: &view, depth: None, size: [cfg.width, cfg.height], format: cfg.format };
                presentation.render_profiled(app, gpu, target, &mut sink)?;
                sink.finish(gpu);
                rendered_profiled = true;
            }
        }
        if !rendered_profiled {
            let target = FrameTarget { color: &view, depth: None, size: [cfg.width, cfg.height], format: cfg.format };
            presentation.render_window(app, gpu, target)?;
        }
        if let Some(capture) = capture {
            capture.capture_if_requested(gpu, &frame.texture);
        }
        if let Some(t) = timer.as_deref_mut() {
            t.mark(4, Instant::now());
        }
        gpu.queue.present(frame);
        if reconfigure {
            crate::native_surface::configure(gpu, surface, cfg);
        }
        if let Some(t) = timer && let Some(server) = &self.server {
            t.mark(5, Instant::now());
            let total_ms: f32 = t.cpu_stages.into_iter().flatten().sum();
            let renderer = presentation.scene_renderer();
            let draw_items = app.world.get_resource::<ExtractedScene>()
                .map_or(0, |scene| u32::try_from(scene.draws.len()).unwrap_or(u32::MAX));
            let mesh_bytes = renderer.all_meshes().iter().map(|m| m.vram_bytes).sum();
            let counters = collect_counters(app, draw_items, mesh_bytes);
            let memory = self.mem_sampler.maybe_sample(app, renderer, Instant::now());
            let gpu_frame = if rendered_profiled {
                RemoteGpuFrame::Pending
            } else if gpu.caps.timestamp_query_disabled_by_config {
                RemoteGpuFrame::NotSampled("DisabledByFlag".into())
            } else {
                RemoteGpuFrame::NotSampled("Unsupported".into())
            };
            let sample = RemoteProfilerFrame {
                frame_no: t.frame_no,
                total_ms,
                cpu_stages: t.cpu_stages,
                counters,
                gpu: gpu_frame,
                memory,
            };
            if let Some(live) = &self.live_gpu {
                self.pending.push_and_flush(sample, live, server);
            } else {
                server.try_send_frame(sample);
            }
        }
        Ok(true)
    }
}
