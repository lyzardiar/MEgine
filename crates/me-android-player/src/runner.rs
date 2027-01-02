use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};

use android_activity::AndroidApp;
use me_gpu::{GpuDevice, GpuDeviceConfig, GpuError, wgpu};
use me_platform::redraw_pacer::RedrawPacer;
use me_platform::vfs_android::{AndroidAssetMount, AndroidSaveMount};
use me_render::FrameTarget;
use serde_json::{Value, json};
use winit::{application::ApplicationHandler, event::WindowEvent, event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    platform::android::EventLoopBuilderExtAndroid, window::{Window, WindowId}};

use crate::{BootAssets, BootError, BootStage, ErrorCode, jni_bridge, logcat, presentation::Presentation,
    report::LaunchReport, surface::{Surface, SurfaceBlit}};

pub fn run(app: AndroidApp, report: &mut LaunchReport) -> Result<(), BootError> {
    let mut builder = EventLoop::builder();
    builder.with_android_app(app.clone());
    let events = builder.build().map_err(|error| BootError::new(BootStage::NativeInit, ErrorCode::GpuDeviceRequestFailed, error))?;
    let mut runner = Runner {
        app, report, window: None, gpu: None, player: None, surface: None,
        issue: Arc::new(Mutex::new(None)), failure: None, last_frame: None, active: false, resumed: false, resized: false,
        first_acquire_logged: false, next_safe_area_sample: None, redraw_pacer: RedrawPacer::default(),
    };
    events.run_app(&mut runner).map_err(|error| BootError::new(runner.report.stage, ErrorCode::GpuDeviceRequestFailed, error))?;
    runner.failure.map_or(Ok(()), Err)
}

struct Runner<'a> {
    app: AndroidApp,
    report: &'a mut LaunchReport,
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    player: Option<Presentation>,
    surface: Option<Surface>,
    issue: Arc<Mutex<Option<(ErrorCode, String)>>>,
    failure: Option<BootError>,
    last_frame: Option<Instant>,
    redraw_pacer: RedrawPacer,
    active: bool,
    resumed: bool,
    resized: bool,
    first_acquire_logged: bool,
    next_safe_area_sample: Option<Instant>,
}

impl Runner<'_> {
    fn fail(&mut self, events: &ActiveEventLoop, error: BootError) {
        let keep_dialog = self.report.rendered_frames == 0 && jni_bridge::fatal_dialog(&self.app, &error);
        self.report.fail(BootError { stage: error.stage, code: error.code, asset: error.asset.clone(), message: error.message.clone() });
        self.failure = Some(error);
        self.drop_surface();
        if !keep_dialog { events.exit(); }
    }

    fn window(&self) -> &Arc<Window> { self.window.as_ref().expect("window available in foreground") }

    fn start(&mut self, events: &ActiveEventLoop) -> Result<(), BootError> {
        self.report.stage = BootStage::GpuInit;
        if self.window.is_none() {
            let window = events.create_window(Window::default_attributes().with_title("MEngine Player")).map_err(surface_failure)?;
            self.window = Some(Arc::new(window));
        }
        let window = Arc::clone(self.window());
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 { return Ok(()); }
        let (gpu, raw) = GpuDevice::new_for_android_surface(GpuDeviceConfig::default(), window).map_err(gpu_failure)?;
        let issue = Arc::clone(&self.issue);
        gpu.device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            let code = if matches!(error, wgpu::Error::OutOfMemory { .. }) { ErrorCode::GpuOutOfMemory }
                else { ErrorCode::GpuDeviceRequestFailed };
            issue.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert_with(|| (code, error.to_string()));
        }));
        let issue = Arc::clone(&self.issue);
        gpu.device.set_device_lost_callback(move |reason, message| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                issue.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get_or_insert((ErrorCode::GpuDeviceRequestFailed, message));
            }
        });
        self.report.graphics_backend = format!("{:?}", gpu.caps.backend);
        self.report.adapter_name = Some(gpu.caps.adapter_name.clone());
        self.report.is_fallback_adapter = gpu.caps.is_software;
        self.report.stage = BootStage::VfsMount;
        let apk = Arc::new(AndroidAssetMount::new(self.app.asset_manager()));
        let mut boot = BootAssets::load(apk.clone()).map_err(|error| { self.report.stage = error.stage; error })?;
        self.report.stage = BootStage::GpuInit;
        let surface = Surface::new(&gpu, raw, [size.width, size.height], None, boot.frame_pacing.vsync).map_err(surface_failure)?;
        boot.vfs.mount(10, Arc::new(AndroidSaveMount::new(self.app.internal_data_path())));
        self.report.project_name.clone_from(&boot.project.name);
        self.report.startup_scene.clone_from(&boot.index.startup_scene);
        if !boot.build_id.is_empty() { self.report.build_id.clone_from(&boot.build_id); }
        self.report.stage = BootStage::SceneRestore;
        tracing::info!(stage = "scene_restore", backend = %self.report.graphics_backend, "Android startup progress");
        let mut player = Presentation::new(Arc::clone(&gpu), surface.render_format, boot, &apk, &self.app)?;
        self.report.audio_backend = if player.audio().is_headless() { "Mock" } else { "AAudio" };
        self.player = Some(player);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.update_geometry();
        self.report.stage = BootStage::FirstFrame;
        tracing::info!(stage = "request_redraw", "Android startup progress");
        self.window().request_redraw();
        Ok(())
    }

    fn attach_surface(&mut self, raw: Option<wgpu::Surface<'static>>) -> Result<(), BootError> {
        self.attach_surface_with_blit(raw, None)
    }

    fn attach_surface_with_blit(&mut self, raw: Option<wgpu::Surface<'static>>, blit: Option<SurfaceBlit>) -> Result<(), BootError> {
        if raw.is_none() && self.app.native_window().is_none() { return Ok(()); }
        let gpu = self.gpu.as_ref().expect("GPU available after startup");
        let window = Arc::clone(self.window());
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 { return Ok(()); }
        let raw = match raw {
            Some(raw) => raw,
            None => gpu.create_surface(window).map_err(gpu_failure)?,
        };
        let format = self.player.as_ref().map(|player| player.format);
        let vsync = self.player.as_ref().is_none_or(|player| player.frame_pacing().vsync);
        self.surface = Some(Surface::new_reusing_blit(gpu, raw, [size.width, size.height], format, vsync, blit).map_err(surface_failure)?);
        self.update_geometry();
        self.window().request_redraw();
        Ok(())
    }

    fn reconfigure_surface(&mut self) -> Result<(), BootError> {
        let Some((raw, blit)) = self.surface.take().map(Surface::into_parts) else {
            return self.attach_surface_with_blit(None, None);
        };
        self.attach_surface_with_blit(Some(raw), blit)
    }

    fn update_geometry(&mut self) {
        let window = self.window();
        let scale = window.scale_factor();
        let origin = window.inner_position().ok().map_or([0, 0], |pos| [pos.x, pos.y]);
        let Some(surface) = &self.surface else { return; };
        self.report.target_size = [surface.config.width, surface.config.height];
        self.report.surface_format = Some(format!("{:?}", surface.config.format));
        self.report.render_format = Some(format!("{:?}", surface.render_format));
        self.report.window_origin = origin;
        self.report.scale_factor = scale;
        self.refresh_safe_area(true);
    }

    fn refresh_safe_area(&mut self, geometry_changed: bool) {
        let now = Instant::now();
        if !geometry_changed && self.next_safe_area_sample.is_some_and(|next| now < next) { return; }
        self.next_safe_area_sample = Some(now + Duration::from_millis(100));
        let size = self.report.target_size;
        let insets = jni_bridge::safe_area(&self.app, size).unwrap_or_default();
        if geometry_changed || self.report.safe_area_px != insets {
            self.report.safe_area_px = insets;
            if let Some(player) = &mut self.player { player.resize_input(size, self.report.scale_factor as f32, insets); }
        }
    }

    fn release_surface(&mut self) {
        if let Some(gpu) = &self.gpu {
            let _ = gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(2)) });
        }
        self.surface = None;
        if let Some(player) = &mut self.player { player.release_frame_targets(); }
        self.last_frame = None;
    }

    fn drop_surface(&mut self) {
        if let Some(player) = &mut self.player { player.suspend(); }
        self.release_surface();
    }

    fn draw(&mut self) -> Result<(), BootError> {
        self.refresh_safe_area(false);
        let Some(surface) = &mut self.surface else { return Ok(()); };
        let Some(gpu) = &self.gpu else { return Ok(()); };
        let player = self.player.as_mut().expect("assembled player for configured surface");
        surface.set_vsync(gpu, player.frame_pacing().vsync);
        let stage = self.report.stage;
        let gpu_issue = |issue: &Mutex<Option<(ErrorCode, String)>>| {
            issue.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take().map(|(code, message)| BootError::new(stage, code, message))
        };
        if let Some(error) = gpu_issue(&self.issue) { return Err(error); }
        let first_frame = self.report.rendered_frames == 0;
        if first_frame && !std::mem::replace(&mut self.first_acquire_logged, true) {
            tracing::info!(stage = "surface_acquire", "Android startup progress");
        }
        let acquired = surface.raw.get_current_texture();
        let (frame, reconfigure) = match acquired {
            wgpu::CurrentSurfaceTexture::Success(frame) => (frame, false),
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => (frame, true),
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(()),
            wgpu::CurrentSurfaceTexture::Outdated => return self.reconfigure_surface(),
            wgpu::CurrentSurfaceTexture::Lost => {
                self.release_surface();
                return if self.app.native_window().is_some() { self.attach_surface(None) } else { Ok(()) };
            }
            wgpu::CurrentSurfaceTexture::Validation => return Err(gpu_issue(&self.issue).unwrap_or_else(|| surface_failure("surface validation failed"))),
        };
        let now = Instant::now();
        let dt = self.last_frame.map(|last| (now - last).as_secs_f32().min(0.1));
        let size = self.report.target_size;
        player.prepare_frame(size, dt).map_err(|error| BootError::new(stage, ErrorCode::SceneLoadFailed, error))?;
        if first_frame { tracing::info!(stage = "frame_submit", "Android startup progress"); }
        surface.draw(gpu, &frame, |color| player.draw(FrameTarget { color, depth: None, size, format: surface.render_format },
            self.report.scale_factor as f32));
        if let Some(error) = gpu_issue(&self.issue) { return Err(error); }
        if first_frame { tracing::info!(stage = "frame_present", "Android startup progress"); }
        self.window.as_ref().expect("foreground window").pre_present_notify();
        gpu.queue.present(frame);
        if first_frame {
            tracing::info!(stage = "gpu_wait", "Android startup progress");
            gpu.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(2)) })
                .map_err(|error| BootError::new(stage, ErrorCode::GpuDeviceRequestFailed, error))?;
        }
        if let Some(error) = gpu_issue(&self.issue) { return Err(error); }
        self.last_frame = Some(if self.last_frame.is_none() { Instant::now() } else { now });
        self.report.rendered_frames += 1;
        self.report.ui_click_count = player.click_count();
        if self.report.rendered_frames == 1 {
            self.report.stage = BootStage::Running;
            self.report.emit("Ready");
        }
        if self.resumed {
            self.resumed = false;
            self.lifecycle("Resumed", json!({ "frame_restored": true }));
        } else if self.resized {
            self.lifecycle("Resized", json!({}));
        }
        self.resized = false;
        if reconfigure {
            self.reconfigure_surface()?;
        }
        Ok(())
    }

    fn lifecycle(&self, event: &str, mut data: Value) {
        data["event"] = json!(event);
        data["pid"] = json!(self.report.pid);
        data["rendered_frames"] = json!(self.report.rendered_frames);
        data["target_size"] = json!(self.report.target_size);
        data["window_origin"] = json!(self.report.window_origin);
        data["scale_factor"] = json!(self.report.scale_factor);
        data["safe_area_px"] = json!(self.report.safe_area_px);
        data["ui_click_count"] = json!(self.report.ui_click_count);
        logcat::json("MENGINE_LIFECYCLE", &data, false);
    }
}

impl ApplicationHandler for Runner<'_> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        events.set_control_flow(ControlFlow::Wait);
        if self.failure.is_some() || self.surface.is_some() { return; }
        self.active = true;
        let result = if let Some(player) = &mut self.player {
            player.audio().resume_session();
            self.resumed = true;
            if self.app.native_window().is_some() { self.attach_surface(None) } else { Ok(()) }
        } else {
            self.start(events)
        };
        if let Err(error) = result { self.fail(events, error); }
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.redraw_pacer.reset(events);
        let was_active = std::mem::take(&mut self.active) && self.player.is_some();
        self.app.hide_soft_input(false);
        self.drop_surface();
        events.set_control_flow(ControlFlow::Wait);
        if was_active { self.lifecycle("Suspended", json!({ "surface_dropped": true, "audio_paused": true })); }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let window = self.window.as_deref().filter(|_| self.surface.is_some());
        self.redraw_pacer.wake(events, window);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.failure.is_some() { return; }
        let result = match event {
            WindowEvent::CloseRequested => { events.exit(); Ok(()) }
            WindowEvent::Resized(size) if self.active && self.window.is_some() && self.app.native_window().is_some() => {
                if size.width == 0 || size.height == 0 {
                    self.release_surface();
                    self.redraw_pacer.reset(events);
                    self.report.safe_area_px = [0.0; 4];
                    if let Some(player) = &mut self.player { player.resize_input([size.width, size.height], self.report.scale_factor as f32, [0.0; 4]); }
                    return;
                }
                if self.gpu.is_none() { self.start(events) } else {
                    self.resized = true;
                    self.reconfigure_surface()
                }
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(true) if self.surface.is_some() => {
                self.update_geometry(); Ok(())
            }
            WindowEvent::Focused(false) => {
                if let Some(player) = &mut self.player { player.cancel_input(); }
                self.app.hide_soft_input(false);
                Ok(())
            }
            WindowEvent::Touch(touch) if self.active && self.window.as_ref().is_some_and(|window| window.has_focus()) => {
                let size = self.surface.as_ref().map_or([0; 2], |surface| [surface.config.width, surface.config.height]);
                if let Some(player) = &mut self.player { player.touch(touch, size, self.report.scale_factor as f32); }
                Ok(())
            }
            WindowEvent::RedrawRequested if self.surface.is_some() => {
                let now = Instant::now();
                if !self.redraw_pacer.can_draw(now) { return; }
                let result = self.draw();
                if result.is_ok() && self.surface.is_some() {
                    let player = self.player.as_ref().expect("assembled player for configured surface");
                    let window = self.window.as_deref().expect("window available in foreground");
                    self.redraw_pacer.next(events, window, now, player.frame_pacing().frame_period());
                }
                result
            }
            _ => Ok(()),
        };
        if let Err(error) = result { self.fail(events, error); }
    }

    fn memory_warning(&mut self, _: &ActiveEventLoop) {
        if let Some(player) = &mut self.player { player.trim(); }
        self.lifecycle("LowMemory", json!({}));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.drop_surface();
        self.player = None;
        self.gpu = None;
        self.lifecycle("Exiting", json!({}));
    }
}

fn gpu_failure(error: GpuError) -> BootError {
    let code = if matches!(error, GpuError::NoAdapter | GpuError::Surface(_)) { ErrorCode::NoCompatibleGpuAdapter }
        else { ErrorCode::GpuDeviceRequestFailed };
    BootError::new(BootStage::GpuInit, code, error)
}

fn surface_failure(error: impl std::fmt::Display) -> BootError {
    BootError::new(BootStage::GpuInit, ErrorCode::GpuDeviceRequestFailed, error)
}
