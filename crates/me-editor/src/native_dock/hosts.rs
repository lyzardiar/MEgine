use super::{AcquireRetry, LANE_WIDTH, MIN_SIZE, physical_lane, reachable_position};
use crate::{EditorState, NativeEditorRunner, profiler_cpu::{Scope, measure_with_timestamps}, slow_frame::{AcquireSample, PresentSample, Timing}};
use me_gpu::{GpuDevice, wgpu};
use me_ui::{FloatingDockWindow, UiRect};
use std::{collections::BTreeMap, sync::Arc, time::{Duration, Instant}};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    event_loop::ActiveEventLoop,
    window::{Window, WindowId},
};

#[derive(Default)]
pub(crate) struct Hosts {
    pub(crate) windows: BTreeMap<u64, Host>,
    pub(crate) focused: Option<u64>,
    pub(crate) source: Option<u64>,
    pub(super) primary_cursor: Option<PhysicalPosition<f64>>,
    #[cfg(windows)]
    pub(super) preview_cursor: Option<[f32; 2]>,
    #[cfg(windows)]
    pub(super) drag_preview: Option<super::drag_preview::Preview>,
}

pub(crate) struct Host {
    // Disconnect accessibility before destroying the HWND and release its swapchain first.
    #[cfg(windows)]
    pub(crate) reader: crate::screen_reader::windows::WindowScreenReader,
    surface: wgpu::Surface<'static>,
    acquire_retry: AcquireRetry,
    pub(crate) window: Arc<Window>,
    config: wgpu::SurfaceConfiguration,
    lane: u32,
    title: String,
    last_position: [f32; 2],
    last_desktop: Option<[i32; 2]>,
    last_size: [f32; 2],
    applied_minimum: ([u32; 2], f64),
    min_resize_requested: bool,
    hidden: bool,
    #[cfg(windows)]
    no_activate: bool,
    pub(super) occluded: bool,
    pub(super) cursor: Option<PhysicalPosition<f64>>,
}

pub(super) fn origin(window: &Window) -> [f32; 2] {
    let p = window.inner_position().unwrap_or_default();
    [p.x as f32, p.y as f32]
}

fn placement(
    event_loop: &ActiveEventLoop,
    main: [f32; 2],
    model: &FloatingDockWindow,
    size: [u32; 2],
) -> PhysicalPosition<i32> {
    let monitors: Vec<_> = event_loop
        .available_monitors()
        .map(|m| UiRect {
            x: m.position().x as f32,
            y: m.position().y as f32,
            width: m.size().width as f32,
            height: m.size().height as f32,
        })
        .collect();
    let [x, y] = reachable_position(
        model
            .desktop_position
            .map(|p| p.map(|v| v as f32))
            .unwrap_or([main[0] + model.position[0], main[1] + model.position[1]]),
        size,
        &monitors,
        main,
    );
    PhysicalPosition::new(x, y)
}

pub(crate) fn surface_limit(gpu: &GpuDevice) -> u32 {
    gpu.device
        .limits()
        .max_texture_dimension_2d
        .min(LANE_WIDTH as u32 - 1)
}

/// The OS may deliver a transient oversized or minimized client before applying
/// window constraints. Never pass a zero or oversized dimension to wgpu.
pub(crate) fn surface_size(gpu: &GpuDevice, size: PhysicalSize<u32>) -> PhysicalSize<u32> {
    clamp_surface_size(size, surface_limit(gpu))
}

fn clamp_surface_size(size: PhysicalSize<u32>, max: u32) -> PhysicalSize<u32> {
    PhysicalSize::new(size.width.clamp(1, max), size.height.clamp(1, max))
}

fn update_surface_size(config: &mut wgpu::SurfaceConfiguration, size: PhysicalSize<u32>) -> bool {
    if config.width == size.width && config.height == size.height { return false; }
    config.width = size.width;
    config.height = size.height;
    true
}

pub(crate) fn resize_surface(gpu: &GpuDevice, surface: &wgpu::Surface<'static>, config: &mut wgpu::SurfaceConfiguration, size: PhysicalSize<u32>, window: Option<&Window>, dock_window_id: Option<u64>, retry: &mut AcquireRetry) {
    let previous_size = [config.width, config.height];
    if !update_surface_size(config, size) { return; }
    cancel_acquire_retry(surface, retry);
    let started = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(Instant::now);
    surface.configure(&gpu.device, config);
    if let Some(elapsed) = started.map(|start| start.elapsed()).filter(|elapsed| *elapsed >= Duration::from_millis(100)) {
        tracing::debug!(target: "me_editor::slow_frame",
            window_id = ?window.map(Window::id), window_role = if dock_window_id.is_some() { "floating" } else { "primary" },
            ?dock_window_id, backend = ?gpu.caps.backend, ?previous_size,
            surface_size = ?[config.width, config.height], present_mode = ?config.present_mode,
            configure_ms = elapsed.as_secs_f64() * 1000.0, "slow surface resize configure");
    }
}

type DockFrame = (u64, WindowId, wgpu::SurfaceTexture);

/// Measure primary throughput at its own present boundary, independent of dock order.
pub(crate) fn present_frames(gpu: &GpuDevice, primary: Option<wgpu::SurfaceTexture>, primary_window_id: Option<WindowId>, dock_frames: Vec<DockFrame>, capture: Option<&mut me_gpu::NativeWindowCapture>, mut timing: Option<&mut Timing>) -> (Option<Instant>, Instant) {
    let mut present = |frame, window_id, dock_window_id: Option<u64>| {
        let started = timing.is_some().then(Instant::now);
        gpu.queue.present(frame);
        let finished = (started.is_some() || dock_window_id.is_none()).then(Instant::now);
        if let (Some(timing), Some(started), Some(finished)) = (timing.as_deref_mut(), started, finished) {
            timing.record_present_call(PresentSample { window_id, dock_window_id, duration: finished.duration_since(started) });
        }
        finished
    };
    let primary_time = primary.and_then(|frame| {
        if let Some(capture) = capture { capture.capture_if_requested(gpu, &frame.texture); }
        present(frame, primary_window_id, None)
    });
    if dock_frames.is_empty() && let Some(time) = primary_time { return (primary_time, time); }
    let mut finished = None;
    for (dock_id, window_id, frame) in dock_frames { finished = present(frame, Some(window_id), Some(dock_id)); }
    (primary_time, finished.unwrap_or_else(Instant::now))
}

fn surface_can_acquire(size: PhysicalSize<u32>, minimized: Option<bool>, visible: Option<bool>) -> bool {
    size.width > 0 && size.height > 0 && minimized != Some(true) && visible != Some(false)
}

pub(crate) fn window_can_acquire(window: &Window) -> bool {
    surface_can_acquire(window.inner_size(), window.is_minimized(), window.is_visible())
}

pub(crate) fn acquire_frame(
    gpu: &GpuDevice,
    window: &Arc<Window>,
    surface: &mut wgpu::Surface<'static>,
    config: &wgpu::SurfaceConfiguration,
    retry: &mut AcquireRetry,
    timing: Option<&mut Timing>,
) -> (Option<wgpu::SurfaceTexture>, bool) {
    acquire_window_frame(gpu, window, surface, config, None, retry, timing)
}

fn set_acquire_budget(surface: &wgpu::Surface<'static>, budget: Option<Duration>) {
    #[cfg(windows)]
    // This guard is scoped to the setter and released before public wgpu operations.
    if let Some(surface) = unsafe { surface.as_hal::<wgpu::hal::api::Vulkan>() } {
        surface.set_pre_acquire_timeout(budget);
    }
    #[cfg(not(windows))]
    let _ = (surface, budget);
}

pub(crate) fn cancel_acquire_retry(surface: &wgpu::Surface<'static>, retry: &mut AcquireRetry) {
    if retry.reset() { set_acquire_budget(surface, None); }
}

fn surface_is_occluded(current: &wgpu::CurrentSurfaceTexture) -> bool { matches!(current, wgpu::CurrentSurfaceTexture::Occluded) }

fn acquire_window_frame(gpu: &GpuDevice, window: &Arc<Window>, surface: &mut wgpu::Surface<'static>,
    config: &wgpu::SurfaceConfiguration, dock_window_id: Option<u64>, retry: &mut AcquireRetry, timing: Option<&mut Timing>) -> (Option<wgpu::SurfaceTexture>, bool) {
    use wgpu::CurrentSurfaceTexture::*;
    if !retry.can_acquire(Instant::now()) { return (None, false); }
    let adaptive = cfg!(windows) && gpu.caps.backend == wgpu::Backend::Vulkan;
    if adaptive && let Some(budget) = retry.changed_budget() { set_acquire_budget(surface, Some(budget)); }
    let debug = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG);
    let trace = adaptive || debug || timing.is_some();
    let scope = if dock_window_id.is_some() { Scope::FloatingSurfaceWait } else { Scope::PrimarySurfaceWait };
    #[cfg(windows)]
    let vk_surface = debug.then(|| unsafe {
        // Read the handle for log correlation without operating on the surface.
        surface.as_hal::<wgpu::hal::api::Vulkan>()?.raw_native_handle()
    }).flatten();
    #[cfg(not(windows))]
    let vk_surface: Option<u64> = None;
    let mut initial_probe_miss = None;
    let (current, acquire_timestamps) = measure_with_timestamps(scope, trace, || {
        let probe_started = (adaptive && retry.initial_probe_pending()).then(Instant::now);
        let current = surface.get_current_texture();
        if let Some(started) = probe_started && matches!(&current, Timeout) {
            let probe_elapsed = started.elapsed();
            // A Vulkan Timeout returns before any image is acquired. Give the original demand one full wait.
            retry.finish_initial_probe();
            if let Some(budget) = retry.changed_budget() { set_acquire_budget(surface, Some(budget)); }
            initial_probe_miss = Some((probe_elapsed, Instant::now()));
            return surface.get_current_texture();
        }
        current
    });
    let timed_out = retry.timed_out() || initial_probe_miss.is_some();
    if adaptive {
        match &current {
            Timeout => retry.timeout(Instant::now()),
            Success(_) | Suboptimal(_) => {
                if let Some((start, end)) = acquire_timestamps {
                    let attempt_started = initial_probe_miss.map_or(start, |(_, retry_started)| retry_started);
                    retry.success(end.duration_since(attempt_started));
                }
            }
            _ => cancel_acquire_retry(surface, retry),
        }
    }
    let occluded = surface_is_occluded(&current);
    let (frame, result, recovery) = match current {
        Success(frame) => (Some(frame), "Success", None),
        Suboptimal(frame) => (Some(frame), "Suboptimal", None),
        Outdated => {
            surface.configure(&gpu.device, config);
            if timed_out { retry.reconfigured(Instant::now()); }
            (None, "Outdated", Some("Reconfigured"))
        }
        Lost => {
            let recovery = match gpu.create_surface(Arc::clone(window)) {
                Ok(replacement) if replacement.get_capabilities(&gpu.adapter).formats.contains(&config.format) => {
                    *surface = replacement;
                    *retry = AcquireRetry::default();
                    surface.configure(&gpu.device, config);
                    if timed_out { retry.reconfigured(Instant::now()); }
                    "Replaced"
                }
                Ok(_) => "UnsupportedFormat",
                Err(_) => "CreateFailed",
            };
            (None, "Lost", Some(recovery))
        }
        Timeout => (None, "Timeout", None),
        Occluded => (None, "Occluded", None),
        Validation => (None, "Validation", None),
    };
    let initial_probe_timeout_ms = initial_probe_miss.map(|(elapsed, _)| elapsed.as_secs_f64() * 1000.0);
    #[cfg(windows)]
    tracing::trace!(target: "me_editor::slow_frame", hwnd = u64::from(window.id()), ?dock_window_id, ?vk_surface, result, ?recovery, ?initial_probe_timeout_ms, "surface acquire");
    if let Some((started, finished)) = acquire_timestamps {
        let acquire = finished.duration_since(started);
        let recovery_time = recovery.map(|_| finished.elapsed());
        if let Some(timing) = timing {
            timing.record_acquire(AcquireSample { window_id: window.id(), dock_window_id, result, recovery, acquire, recovery_time });
        }
        if debug && acquire + recovery_time.unwrap_or_default() >= Duration::from_millis(100) {
            tracing::debug!(target: "me_editor::slow_frame",
                window_id = ?window.id(), window_role = if dock_window_id.is_some() { "floating" } else { "primary" },
                ?dock_window_id, ?vk_surface, ?result, ?recovery, backend = ?gpu.caps.backend,
                surface_size = ?[config.width, config.height], present_mode = ?config.present_mode,
                focused = window.has_focus(), minimized = ?window.is_minimized(),
                acquire_ms = acquire.as_secs_f64() * 1000.0, recovery_ms = ?recovery_time.map(|d| d.as_secs_f64() * 1000.0),
                ?initial_probe_timeout_ms,
                "slow surface acquire");
        }
    }
    (frame, occluded)
}

fn client_minimum(scale: f32, max: u32) -> [u32; 2] {
    let scale = scale.clamp(0.5, 4.0);
    MIN_SIZE.map(|axis| ((axis as f32 * scale).ceil() as u32).min(max))
}

fn client_size(saved: [f32; 2], minimum: [u32; 2], max: u32) -> [u32; 2] {
    std::array::from_fn(|i| (saved[i].round() as u32).clamp(minimum[i], max))
}

fn grow_to_minimum(size: PhysicalSize<u32>, minimum: [u32; 2], requested: &mut bool) -> Option<PhysicalSize<u32>> {
    let target = PhysicalSize::new(size.width.max(minimum[0]), size.height.max(minimum[1]));
    if size == target {
        *requested = false;
        return None;
    }
    (!std::mem::replace(requested, true)).then_some(target)
}

impl Host {
    fn create(
        event_loop: &ActiveEventLoop,
        gpu: &GpuDevice,
        cfg: &wgpu::SurfaceConfiguration,
        model: &FloatingDockWindow,
        main: [f32; 2],
        lane: u32,
        scale: f32,
        no_activate: bool,
        #[cfg(windows)] proxy: winit::event_loop::EventLoopProxy<crate::EditorUserEvent>,
    ) -> Result<Self, String> {
        let max = surface_limit(gpu);
        let minimum = client_minimum(scale, max);
        let size = client_size(model.size, minimum, max);
        let attributes = Window::default_attributes()
            .with_title(format!("{} — MEngine", model.title))
            .with_active(!no_activate)
            .with_visible(false)
            .with_resizable(true)
            .with_inner_size(PhysicalSize::new(size[0], size[1]))
            .with_min_inner_size(PhysicalSize::new(minimum[0], minimum[1]))
            .with_max_inner_size(PhysicalSize::new(max, max))
            .with_position(placement(event_loop, main, model, size));
        let window = Arc::new(
            event_loop
                .create_window(attributes)
                .map_err(|e| e.to_string())?,
        );
        #[cfg(windows)]
        let reader = {
            let mut reader =
                crate::screen_reader::windows::WindowScreenReader::new(event_loop, &window, proxy);
            reader.set_native_dock(model.window_id);
            reader
        };
        let surface = gpu
            .create_surface(Arc::clone(&window))
            .map_err(|e| e.to_string())?;
        let caps = surface.get_capabilities(&gpu.adapter);
        if !caps.formats.contains(&cfg.format) {
            return Err("incompatible native surface format".into());
        }
        let physical = surface_size(gpu, window.inner_size());
        let mut config = surface
            .get_default_config(&gpu.adapter, physical.width.max(1), physical.height.max(1))
            .ok_or("native surface has no supported presentation mode")?;
        config.format = cfg.format;
        config.present_mode = if caps.present_modes.contains(&cfg.present_mode) {
            cfg.present_mode
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let started = tracing::enabled!(target: "me_editor::slow_frame", tracing::Level::DEBUG).then(Instant::now);
        surface.configure(&gpu.device, &config);
        if let Some(elapsed) = started.map(|start| start.elapsed()).filter(|elapsed| *elapsed >= Duration::from_millis(100)) {
            tracing::debug!(target: "me_editor::slow_frame", window_id = ?window.id(), window_role = "floating",
                dock_window_id = model.window_id, backend = ?gpu.caps.backend, surface_size = ?[config.width, config.height],
                present_mode = ?config.present_mode, configure_ms = elapsed.as_secs_f64() * 1000.0, "slow surface create configure");
        }
        let window_scale = window.scale_factor();
        Ok(Self {
            #[cfg(windows)]
            reader,
            window,
            surface,
            acquire_retry: AcquireRetry::default(),
            config,
            lane,
            hidden: true,
            #[cfg(windows)]
            no_activate,
            occluded: false,
            title: model.title.clone(),
            last_position: model.position,
            last_desktop: model.desktop_position,
            last_size: model.size,
            applied_minimum: (minimum, window_scale),
            min_resize_requested: false,
            cursor: None,
        })
    }

    fn can_acquire(&self) -> bool { !self.hidden && !self.occluded && window_can_acquire(&self.window) }

    #[cfg(windows)]
    fn restore_without_activating(&self) -> bool {
        if !self.no_activate || !self.window.is_maximized() { return true; }
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = self.window.window_handle() else { return false; };
        let RawWindowHandle::Win32(raw) = handle.as_raw() else { return false; };
        // Winit may issue SW_MAXIMIZE or SW_RESTORE when changing a zoomed window.
        unsafe { ShowWindow(raw.hwnd.get() as _, SW_SHOWNOACTIVATE); }
        !self.window.is_maximized()
    }

    fn show(&mut self, show: bool) {
        if self.hidden == show {
            #[cfg(windows)]
            if !self.restore_without_activating() { return; }
            self.hidden = !show;
            if !show { cancel_acquire_retry(&self.surface, &mut self.acquire_retry); }
            self.window.set_visible(show);
        }
    }

    fn sync(
        &mut self,
        event_loop: &ActiveEventLoop,
        gpu: &GpuDevice,
        model: &mut FloatingDockWindow,
        main: [f32; 2],
        scale: f32,
    ) -> Option<UiRect> {
        if model.title != self.title {
            self.window.set_title(&format!("{} — MEngine", model.title));
            self.title.clone_from(&model.title);
        }
        // A model edit comes from a tab drag or loading a workspace. An OS move/resize
        // instead updates the model. Do not drag the tool along when the main window moves.
        let moved = model.position != self.last_position || model.desktop_position != self.last_desktop;
        let resized = model.size != self.last_size;
        #[cfg(windows)]
        if (moved || resized) && !self.restore_without_activating() { return None; }
        let max = surface_limit(gpu);
        let minimum = client_minimum(scale, max);
        if moved {
            if self.window.is_maximized() {
                self.window.set_maximized(false);
            }
            self.window.set_outer_position(placement(event_loop, main, model, client_size(model.size, minimum, max)));
        }
        self.show(true);
        let mut size = self.window.inner_size();
        if self.hidden || self.window.is_minimized() == Some(true) || size.width == 0 || size.height == 0 {
            self.min_resize_requested = false;
            return None;
        }
        let maximized = self.window.is_maximized();
        // Some platforms convert physical constraints using the host window's DPI.
        let constraint = (minimum, self.window.scale_factor());
        if (resized || !maximized) && self.applied_minimum != constraint {
            self.applied_minimum = constraint;
            self.min_resize_requested = false;
            self.window.set_min_inner_size(Some(PhysicalSize::new(minimum[0], minimum[1])));
            size = self.window.inner_size();
        }
        let requested = if resized {
            self.min_resize_requested = true;
            let [w, h] = client_size(model.size, minimum, max);
            Some(PhysicalSize::new(w, h))
        } else if maximized {
            self.min_resize_requested = false;
            None
        } else {
            grow_to_minimum(size, minimum, &mut self.min_resize_requested)
        };
        if let Some(requested) = requested.filter(|requested| *requested != size) {
            let _ = self.window.request_inner_size(requested);
            size = self.window.inner_size();
        }
        let size = clamp_surface_size(size, max);
        if !self.window.is_maximized() {
            if let Ok(p) = self.window.outer_position() {
                model.position = [p.x as f32 - main[0], p.y as f32 - main[1]];
                model.desktop_position = Some([p.x, p.y]);
            }
            model.size = [size.width as f32, size.height as f32];
        }
        self.last_position = model.position;
        self.last_desktop = model.desktop_position;
        self.last_size = model.size;
        resize_surface(gpu, &self.surface, &mut self.config, size, Some(self.window.as_ref()), Some(model.window_id), &mut self.acquire_retry);
        Some(UiRect {
            x: physical_lane(self.lane, scale),
            y: 0.0,
            width: size.width as f32,
            height: size.height as f32,
        })
    }
}

impl Hosts {
    pub(crate) fn window_drawable(&self, id: u64) -> bool {
        self.windows.get(&id).is_some_and(Host::can_acquire)
    }

    pub(crate) fn has_drawable_output(&self, state: &EditorState) -> bool {
        state.native_docks.enabled() && !state.external_projects.routed()
            && state.dock.floating.iter().any(|model| self.window_drawable(model.window_id))
    }

    pub(crate) fn by_id(&self, id: WindowId) -> Option<u64> {
        self.windows
            .iter()
            .find_map(|(&wid, host)| (host.window.id() == id).then_some(wid))
    }

    pub(crate) fn window(&self, wid: Option<u64>) -> Option<&Window> {
        self.windows.get(&wid?).map(|h| h.window.as_ref())
    }

    pub(super) fn has_acquirable_output(&self, state: &EditorState, now: Instant) -> bool {
        !state.external_projects.routed() && state.native_docks.regions().iter().any(|(id, _)| {
            self.windows.get(id).is_some_and(|host| host.acquire_retry.can_acquire(now) && host.can_acquire())
        })
    }

    pub(super) fn acquire_retry_wake(&mut self, now: Instant, state: &EditorState, drawable: bool) -> (Option<Instant>, bool) {
        let (mut deadline, mut redraw) = (None, false);
        for (&id, host) in &mut self.windows {
            if !host.acquire_retry.active() { continue; }
            if drawable && state.native_docks.region(id).is_some() && host.can_acquire() {
                let (next, due) = host.acquire_retry.wake(now);
                deadline = deadline.into_iter().chain(next).min();
                redraw |= due;
            } else {
                cancel_acquire_retry(&host.surface, &mut host.acquire_retry);
            }
        }
        (deadline, redraw)
    }

    pub(crate) fn acquire(
        &mut self,
        gpu: &GpuDevice,
        state: &EditorState,
        mut timing: Option<&mut Timing>,
    ) -> (Vec<(UiRect, wgpu::TextureView)>, Vec<DockFrame>) {
        let mut outputs = Vec::new();
        let mut frames = Vec::new();
        for &(wid, rect) in state.native_docks.regions() {
            let Some(host) = self.windows.get_mut(&wid) else {
                continue;
            };
            if !host.can_acquire() { continue; }
            let (Some(frame), _) = acquire_window_frame(gpu, &host.window, &mut host.surface, &host.config, Some(wid), &mut host.acquire_retry, timing.as_deref_mut())
            else {
                continue;
            };
            outputs.push((rect, frame.texture.create_view(&Default::default())));
            frames.push((wid, host.window.id(), frame));
        }
        (outputs, frames)
    }
}

impl NativeEditorRunner {
    pub(crate) fn sync_game_host_dpi(&mut self) {
        let state = &self.editor_state;
        let game_host = if state
            .dock
            .maximized
            .as_ref()
            .is_some_and(|tab| tab.id == "game_view")
        {
            None
        } else {
            state
                .dock
                .floating
                .iter()
                .find(|model| {
                    state.native_docks.region(model.window_id).is_some()
                        && crate::dock_host::shows_viewport(&model.root, "game_view")
                })
                .map(|model| model.window_id)
        };
        if let Some(window) = self.docks.window(game_host).or(self.window.as_deref())
            && let Some(mut metrics) = self
                .app
                .world
                .get_resource_mut::<crate::game_input::GameViewportMetrics>()
        {
            let dpi = window.scale_factor() as f32;
            if dpi != metrics.dpi_scale {
                metrics.dpi_scale = dpi;
            }
        }
    }

    pub(crate) fn reconcile_docks(&mut self, event_loop: &ActiveEventLoop) {
        let state = &mut self.editor_state;
        if !state.native_docks.enabled() {
            return;
        }
        let hosts = &mut self.docks;
        state.native_docks.regions.clear();
        if state.dock.floating.is_empty() && hosts.windows.is_empty() {
            return;
        }
        let (Some(main), Some(gpu), Some(cfg)) = (&self.window, &self.gpu, &self.config) else {
            return;
        };
        hosts
            .windows
            .retain(|wid, _| state.dock.floating.iter().any(|m| m.window_id == *wid));
        if hosts
            .focused
            .is_some_and(|wid| !hosts.windows.contains_key(&wid))
        {
            hosts.focused = None;
        }
        if state
            .native_docks
            .popup_owner
            .is_some_and(|wid| !hosts.windows.contains_key(&wid))
        {
            state.native_docks.popup_owner = None;
            state.open_menu = crate::state::OpenMenu::None;
        }
        if main.is_minimized() == Some(true) || state.external_projects.routed() {
            for host in hosts.windows.values_mut() {
                host.show(false);
            }
            return;
        }
        let main_pos = origin(main);
        let maximized = state
            .dock
            .maximized
            .as_ref()
            .and_then(|tab| state.dock.tab_location(&tab.id))
            .and_then(|(path, _)| {
                path.strip_prefix('f')?
                    .split_once('_')?
                    .0
                    .parse::<u64>()
                    .ok()
            });
        let mut failures = Vec::new();
        for model in &mut state.dock.floating {
            let wid = model.window_id;
            if maximized == Some(wid) {
                if let Some(host) = hosts.windows.get_mut(&wid) {
                    host.show(false);
                }
                continue;
            }
            if !hosts.windows.contains_key(&wid) {
                let lane = (1..)
                    .find(|&lane| hosts.windows.values().all(|host| host.lane != lane))
                    .unwrap();
                let created = Host::create(
                    event_loop,
                    gpu,
                    cfg,
                    model,
                    main_pos,
                    lane,
                    state.ui_scale_factor,
                    self.no_activate,
                    #[cfg(windows)]
                    self.event_proxy.clone(),
                );
                match created {
                    Ok(host) => {
                        hosts.windows.insert(wid, host);
                    }
                    Err(e) => {
                        failures.push((wid, e));
                        continue;
                    }
                }
            }
            if let Some(rect) = hosts
                .windows
                .get_mut(&wid)
                .and_then(|host| host.sync(event_loop, gpu, model, main_pos, state.ui_scale_factor))
            {
                state.native_docks.regions.push((wid, rect));
            }
        }
        for (wid, reason) in failures {
            state.dock.redock_native_window(wid);
            state.log(
                "ERR",
                format!("Could not open dock window {wid}, returned panels to workspace: {reason}"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_client_minimum_follows_workspace_scale_when_restoring_sizes() {
        let max = 4096;
        for (scale, expected) in [(1.25, [325, 225]), (1.5, [390, 270]), (1.75, [455, 315]), (2.0, [520, 360])] {
            let minimum = client_minimum(scale, max);
            assert_eq!(minimum, expected);
            assert_eq!(client_size([260.0, 180.0], minimum, max), expected);
            assert_eq!(client_size([900.0, 180.0], minimum, max), [900, expected[1]]);
            assert_eq!(client_size([900.0, 720.0], minimum, max), [900, 720]);
        }
        assert_eq!(client_minimum(1.3, max), [338, 234]);
        assert_eq!(client_minimum(1.3125, max), [342, 237]);
        let limited = client_minimum(2.0, 300);
        assert_eq!(limited, [300, 300]);
        assert_eq!(client_size([220.0, 520.0], limited, 300), [300, 300]);
    }

    #[test]
    fn undersized_floating_client_requests_growth_once_until_it_recovers() {
        let mut requested = false;
        let min = client_minimum(2.0, 4096);
        let small = PhysicalSize::new(420, 600);
        let grown = PhysicalSize::new(520, 600);
        assert_eq!(grow_to_minimum(small, min, &mut requested), Some(grown));
        assert_eq!(grow_to_minimum(small, min, &mut requested), None);
        assert_eq!(grow_to_minimum(grown, min, &mut requested), None);
        assert_eq!(grow_to_minimum(small, min, &mut requested), Some(grown));
        assert_eq!(grow_to_minimum(grown, client_minimum(1.25, 4096), &mut requested), None);
    }

    #[test]
    fn acquire_requires_a_nonempty_window_without_an_unavailable_state() {
        let size = PhysicalSize::new(1600, 900);
        assert!(surface_can_acquire(size, Some(false), Some(true)));
        assert!(surface_can_acquire(size, None, None));
        assert!(!surface_can_acquire(size, Some(true), Some(true)));
        assert!(!surface_can_acquire(size, None, Some(false)));
        for size in [PhysicalSize::new(0, 900), PhysicalSize::new(1600, 0)] {
            assert!(!surface_can_acquire(size, Some(false), Some(true)));
        }
    }

    #[test]
    fn surface_occlusion_is_distinct_from_acquire_retries() {
        use wgpu::CurrentSurfaceTexture::*;
        assert!(surface_is_occluded(&Occluded));
        for retry in [Timeout, Outdated, Lost, Validation] { assert!(!surface_is_occluded(&retry)); }
    }

    #[test]
    fn surface_resize_compares_clamped_physical_dimensions() {
        let mut config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            width: 4096,
            height: 900,
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            color_space: wgpu::SurfaceColorSpace::Srgb,
            view_formats: Vec::new(),
        };
        let max = 4096;
        assert!(!update_surface_size(&mut config, clamp_surface_size(PhysicalSize::new(4096, 900), max)));
        assert!(!update_surface_size(&mut config, clamp_surface_size(PhysicalSize::new(8192, 900), max)));
        assert!(update_surface_size(&mut config, clamp_surface_size(PhysicalSize::new(8192, 1080), max)));
        assert_eq!([config.width, config.height], [4096, 1080]);
        assert!(!update_surface_size(&mut config, clamp_surface_size(PhysicalSize::new(8192, 1080), max)));
        assert!(update_surface_size(&mut config, clamp_surface_size(PhysicalSize::new(1920, 1080), max)));
        assert_eq!([config.width, config.height], [1920, 1080]);
    }
}
