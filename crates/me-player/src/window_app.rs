//! Native window event loop, present mode selection, and viewport sizing for `me-player`.

use crate::canvas::PlayerCanvas;
use crate::native_canvas::NativeCanvasInput;
#[cfg(windows)]
use crate::native_screen_reader;
use crate::native_surface;
use crate::presentation::Presentation;
use crate::remote_profiler_loop;
use crate::session::begin_player_session;
use crate::window_settings;
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_platform::redraw_pacer::RedrawPacer;
use me_project::{ProjectError, StartupReporter};
use me_scene::camera_follow_2d::begin_play_camera_follow_2d;
use me_script::frame_pacing_api::FramePacingRuntime;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

pub(crate) fn native_present_mode(
    backend: wgpu::Backend,
    vendor: u32,
    available: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    // On Windows/NVIDIA Vulkan the auto-vsync path can retain OS handles
    // after each presentation. Prefer the editor's tear-free mailbox path
    // on affected adapters when it is actually supported by the surface.
    if cfg!(windows)
        && backend == wgpu::Backend::Vulkan
        && vendor == 0x10de
        && available.contains(&wgpu::PresentMode::Mailbox)
    {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::AutoVsync
    }
}

// Keep the title bar and taskbar accessible on laptop displays. An explicit
// --width or --height always takes precedence, as do headless capture options.
pub(crate) fn portrait_window_size([w, h]: [u32; 2], monitor: Option<[u32; 2]>) -> [u32; 2] {
    let [mw, mh] = monitor.unwrap_or([1280, 900]);
    let scale = 1.0f64
        .min(0.90 * f64::from(mw) / f64::from(w))
        .min(0.86 * f64::from(mh) / f64::from(h));
    [w, h].map(|side| (f64::from(side) * scale).round().max(1.0) as u32)
}

/// Clamp raw frame delta seconds to `[0.0, 0.25]`, mapping non-finite or negative values to `0.0`.
pub(crate) fn sanitize_frame_delta(delta: f32) -> f32 {
    if delta.is_finite() && delta >= 0.0 {
        delta.min(0.25)
    } else {
        0.0
    }
}

pub(crate) struct PlayerWindowApp {
    pub(crate) app: App,
    pub(crate) project: PathBuf,
    pub(crate) legacy_scene: Option<PathBuf>,
    pub(crate) script_entry: Option<String>,
    pub(crate) no_gpu_timestamps: bool,
    pub(crate) profiler_loop: remote_profiler_loop::RemoteProfilerLoop,
    pub(crate) particle_2d_gpu: crate::presentation::ParticleGpu2DSelection,
    pub(crate) launch_window: window_settings::LaunchWindow,
    pub(crate) canvas: Option<PlayerCanvas>,
    pub(crate) canvas_input: NativeCanvasInput,
    #[cfg(windows)]
    pub(crate) screen_reader: Option<native_screen_reader::WindowScreenReader>,
    pub(crate) event_proxy: EventLoopProxy<PlayerUserEvent>,
    pub(crate) window: Option<Arc<Window>>,
    pub(crate) gpu: Option<Arc<GpuDevice>>,
    pub(crate) surface: Option<wgpu::Surface<'static>>,
    pub(crate) surface_config: Option<wgpu::SurfaceConfiguration>,
    pub(crate) window_capture: Option<me_gpu::NativeWindowCapture>,
    pub(crate) presentation: Option<Presentation>,
    pub(crate) last_frame: Option<Instant>,
    pub(crate) redraw_pacer: RedrawPacer,
    pub(crate) vsync_mode: wgpu::PresentMode,
    pub(crate) error: Option<ProjectError>,
    pub(crate) reporter: StartupReporter,
}

pub(crate) enum PlayerUserEvent {
    StartupFailed,
    #[cfg(windows)]
    ScreenReader(native_screen_reader::Event),
}

impl PlayerWindowApp {
    fn fail_graphics(&mut self, event_loop: &ActiveEventLoop, error: impl Into<String>) {
        self.error.get_or_insert_with(|| ProjectError::new("GraphicsInitFailed", error));
        event_loop.exit();
    }
}

impl ApplicationHandler<PlayerUserEvent> for PlayerWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
            if let Err(error) = self.canvas_input.handle(window, canvas, &mut self.app, WindowEvent::Focused(window.has_focus())) {
                self.fail_graphics(event_loop, error);
            } else {
                window.request_redraw();
            }
            return;
        }
        let attrs = self.launch_window.attributes(|| event_loop.primary_monitor().map(|m| [m.size().width, m.size().height]));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => return self.fail_graphics(event_loop, err.to_string()),
        };
        let size = window.inner_size();
        let environment = crate::presentation::ProjectEnvironment::start(&self.project, self.legacy_scene.is_some());
        let config = GpuDeviceConfig { disable_timestamp_query: self.no_gpu_timestamps, ..Default::default() };
        let (gpu, surface) = match GpuDevice::new_for_surface(config, Arc::clone(&window)) {
            Ok(gpu) => gpu,
            Err(err) => return self.fail_graphics(event_loop, err.to_string()),
        };
        let mut canvas = match PlayerCanvas::new(&mut self.app, size.width, size.height, window.scale_factor() as f32, gpu.device.limits().max_texture_dimension_2d) {
            Ok(canvas) => canvas,
            Err(err) => return self.fail_graphics(event_loop, err),
        };
        let text = Presentation::prepare_canvas_fonts(&mut self.app, &gpu, &self.project);
        if let Err(err) = begin_player_session(&mut self.app, &self.project, self.script_entry.take()) {
            return self.fail_graphics(event_loop, err);
        }
        let caps = surface.get_capabilities(&gpu.adapter);
        let Some(format) = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .or_else(|| caps.formats.first().copied())
        else {
            return self.fail_graphics(event_loop, "surface reported no supported texture formats");
        };
        let Some(mut config) = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)) else {
            return self.fail_graphics(event_loop, "surface is not supported by the selected graphics adapter");
        };
        config.format = format;
        let adapter = gpu.adapter.get_info();
        self.vsync_mode = native_present_mode(adapter.backend, adapter.vendor, &caps.present_modes);
        config.present_mode = if self.app.world.resource::<FramePacingRuntime>().0.vsync {
            self.vsync_mode
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        tracing::info!(mode = ?config.present_mode, "Player surface presentation");
        self.window_capture = me_gpu::NativeWindowCapture::configure(&caps, &mut config);
        native_surface::configure(&gpu, &surface, &config);
        let mut presentation = match Presentation::with_startup(&mut self.app, Arc::clone(&gpu), format, &self.project, self.legacy_scene.as_deref(), Some(text), environment) {
            Ok(presentation) => presentation,
            Err(err) => return self.fail_graphics(event_loop, err),
        };

        presentation.begin_window_particle_gpu(&mut self.app, &self.particle_2d_gpu, self.window_capture.is_some());
        presentation.set_splash(crate::presentation::SplashOverlayState::from_settings(self.launch_window.splash(), self.window_capture.is_some()));
        me_scene::animation_2d::AnimationRuntime2D::dispatch_initial_events(&mut self.app.world);
        begin_play_camera_follow_2d(&mut self.app.world);
        canvas.refresh(&mut self.app);
        canvas.report_focus(&self.app);
        #[cfg(windows)]
        {
            self.screen_reader = Some(native_screen_reader::WindowScreenReader::new(event_loop, &window, self.event_proxy.clone()));
            window.set_visible(true);
        }
        self.canvas_input.attach(&window);
        self.profiler_loop.bind(&gpu, self.legacy_scene.as_deref());
        window.request_redraw();
        self.canvas = Some(canvas);
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        self.presentation = Some(presentation);
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_pacer.reset(event_loop);
        if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
            if let Err(error) = self.canvas_input.handle(window, canvas, &mut self.app, WindowEvent::Focused(false)) {
                self.fail_graphics(event_loop, error);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.redraw_pacer.wake(event_loop, self.window.as_deref());
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: PlayerUserEvent) {
        match event {
            PlayerUserEvent::StartupFailed => event_loop.exit(),
            #[cfg(windows)]
            PlayerUserEvent::ScreenReader(event) => {
                if let (Some(window), Some(reader)) = (&self.window, &mut self.screen_reader) {
                    reader.queue(event);
                    window.request_redraw();
                }
            }
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.suspended(event_loop);
        #[cfg(windows)]
        if let Some(mut reader) = self.screen_reader.take() { reader.withdraw(); }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: winit::event::DeviceEvent) {
        if let winit::event::DeviceEvent::MouseMotion { delta: (dx, dy) } = event { self.canvas_input.relative_motion(dx, dy); }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window) = self.window.as_ref().filter(|window| window.id() == id) else { return; };
        if let Some(capture) = &mut self.window_capture && capture.request_from_event(&event) {
            window.request_redraw();
        }
        #[cfg(windows)]
        if let Some(reader) = &mut self.screen_reader { reader.process_event(window, &event); }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Destroyed => {
                #[cfg(windows)]
                self.screen_reader.take();
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => {
                if self.error.is_some() {
                    self.last_frame = None;
                    return;
                }
                if let (Some(window), Some(gpu), Some(surface), Some(cfg), Some(presentation), Some(canvas)) =
                    (&self.window, &self.gpu, &self.surface, &mut self.surface_config, &mut self.presentation, &mut self.canvas)
                {
                    let now = Instant::now();
                    if !self.redraw_pacer.can_draw(now) { return; }
                    let raw_delta = self.last_frame.replace(now).map_or(0.0, |last| now.duration_since(last).as_secs_f32());
                    let delta = sanitize_frame_delta(raw_delta);
                    match self.profiler_loop.step_redraw(
                        window, gpu, surface, cfg, presentation, canvas, &mut self.canvas_input,
                        #[cfg(windows)] self.screen_reader.as_mut(),
                        &mut self.app, self.vsync_mode, self.window_capture.as_mut(), now, delta,
                    ) {
                        Ok(remote_profiler_loop::RedrawOutcome::Suspended) => {
                            self.last_frame = None;
                            self.redraw_pacer.reset(event_loop);
                            return;
                        }
                        Ok(remote_profiler_loop::RedrawOutcome::Presented) if self.reporter.requested() => {
                            let proxy = self.event_proxy.clone();
                            if let Err(err) = self.reporter.window_ready(move || { let _ = proxy.send_event(PlayerUserEvent::StartupFailed); }) {
                                self.error.get_or_insert(err);
                                event_loop.exit();
                                return;
                            }
                        }
                        Ok(_) => {}
                        Err(err) => return self.fail_graphics(event_loop, err),
                    }
                    self.redraw_pacer.next(event_loop, window, now, self.app.world.resource::<FramePacingRuntime>().0.frame_period());
                }
            }
            event => {
                if let Some(presentation) = self.presentation.as_mut().filter(|p| p.has_splash()) {
                    let skip = matches!(&event,
                        WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, .. }
                        | WindowEvent::KeyboardInput { event: winit::event::KeyEvent { state: winit::event::ElementState::Pressed,
                            logical_key: winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape | winit::keyboard::NamedKey::Space), .. }, .. });
                    if skip {
                        presentation.skip_splash();
                        window.request_redraw();
                        return;
                    }
                }
                if let (Some(window), Some(canvas)) = (&self.window, &mut self.canvas) {
                    if matches!(&event, WindowEvent::Resized(size) if size.width == 0 || size.height == 0)
                        || matches!(&event, WindowEvent::Occluded(true)) { self.last_frame = None; self.redraw_pacer.reset(event_loop); }
                    let redraw = matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(_) | WindowEvent::Occluded(false));
                    #[cfg(windows)]
                    let focus_lost = matches!(event, WindowEvent::Focused(false));
                    if let Err(err) = self.canvas_input.handle(window, canvas, &mut self.app, event) {
                        return self.fail_graphics(event_loop, err);
                    }
                    #[cfg(windows)]
                    if focus_lost && let Some(reader) = &mut self.screen_reader { reader.publish(window, &self.app); }
                    if redraw { window.request_redraw(); }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Options;

    #[test]
    fn player_present_requires_supported_windows_nvidia_mailbox() {
        use wgpu::{Backend, PresentMode::*};
        assert_eq!(native_present_mode(Backend::Vulkan, 0x10de, &[Fifo]), AutoVsync);
        assert_eq!(native_present_mode(Backend::Dx12, 0x10de, &[Mailbox]), AutoVsync);
        assert_eq!(native_present_mode(Backend::Vulkan, 0x1002, &[Mailbox]), AutoVsync);
        assert_eq!(
            native_present_mode(Backend::Vulkan, 0x10de, &[Fifo, Mailbox]),
            if cfg!(windows) { Mailbox } else { AutoVsync }
        );
    }

    #[test]
    fn portrait_window_defaults_fit_the_monitor_and_keep_authored_ratio() {
        assert_eq!(portrait_window_size([750, 1334], Some([1920, 1080])), [522, 929]);
        assert_eq!(portrait_window_size([750, 1334], Some([3840, 2160])), [750, 1334]);
        let options = Options::parse(["--width", "480"].into_iter().map(Into::into)).unwrap().unwrap();
        assert!(options.explicit_viewport);
    }

    #[test]
    fn sanitize_frame_delta_clamps_invalid_and_extreme_values() {
        assert_eq!(sanitize_frame_delta(f32::NAN), 0.0);
        assert_eq!(sanitize_frame_delta(f32::INFINITY), 0.0);
        assert_eq!(sanitize_frame_delta(f32::NEG_INFINITY), 0.0);
        assert_eq!(sanitize_frame_delta(-1.0), 0.0);
        assert_eq!(sanitize_frame_delta(0.0), 0.0);
        assert_eq!(sanitize_frame_delta(0.016), 0.016);
        assert_eq!(sanitize_frame_delta(5.0), 0.25);
    }
}
