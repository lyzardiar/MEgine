use crate::{catalog::Store, input, renderer::Renderer, shell::{self, Layout, ProjectBinding}, state::{Effect, Modal, State}};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_project::{ProjectError, Result};
use std::{path::{Path, PathBuf}, process::Command, sync::Arc, time::{Duration, Instant}};
use winit::{application::ApplicationHandler, dpi::{LogicalSize, PhysicalPosition, PhysicalSize}, event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop}, keyboard::{Key, ModifiersState, NamedKey}, window::{CursorIcon, ResizeDirection, Window, WindowId}};

pub fn run(store: Store) -> Result<()> {
    let error = |err: winit::error::EventLoopError| ProjectError::new("GraphicsInitFailed", err.to_string());
    let event_loop = EventLoop::new().map_err(error)?;
    let mut app = HubWindow { state: State::new(store, false), surface: None, layout: None, cursor: None, hover: None,
        down: None, mods: ModifiersState::empty(), error: None, close_after_online: false };
    event_loop.run_app(&mut app).map_err(error)?;
    app.error.map_or(Ok(()), Err)
}

struct HubWindow {
    state: State,
    surface: Option<Surface>,
    layout: Option<Layout>,
    cursor: Option<PhysicalPosition<f64>>,
    hover: Option<String>,
    down: Option<(String, Option<ProjectBinding>)>,
    mods: ModifiersState,
    error: Option<ProjectError>,
    close_after_online: bool,
}

struct Surface {
    window: Arc<Window>,
    gpu: Arc<GpuDevice>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Renderer,
}

impl Surface {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self> {
        let attrs = Window::default_attributes().with_title("MEngine Hub").with_decorations(false)
            .with_inner_size(LogicalSize::new(1120.0, 720.0)).with_min_inner_size(LogicalSize::new(640.0, 480.0));
        let window = event_loop.create_window(attrs).map(Arc::new).map_err(|err| ProjectError::new("GraphicsInitFailed", err.to_string()))?;
        let (gpu, surface) = GpuDevice::new_for_surface(GpuDeviceConfig::default(), window.clone())
            .map_err(|err| ProjectError::new("GraphicsInitFailed", err.to_string()))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| ProjectError::new("GraphicsInitFailed", "surface unsupported by adapter"))?;
        if let Some(format) = surface.get_capabilities(&gpu.adapter).formats.into_iter().find(wgpu::TextureFormat::is_srgb) {
            config.format = format;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let renderer = Renderer::new(&gpu, config.format);
        window.set_ime_allowed(true);
        Ok(Self { window, gpu, surface, config, renderer })
    }

    fn draw(&mut self, tree: &me_ui::UiTree, size: [u32; 2]) {
        if [self.config.width, self.config.height] != size {
            [self.config.width, self.config.height] = size;
            self.surface.configure(&self.gpu.device, &self.config);
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.renderer.draw(&self.gpu, tree, &frame.texture.create_view(&Default::default()), size);
                self.gpu.queue.present(frame);
            }
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                self.window.request_redraw();
            }
            _ => {}
        }
    }
}

impl HubWindow {
    fn redraw(&self) { if let Some(surface) = &self.surface { surface.window.request_redraw(); } }

    fn effect(&mut self, event_loop: &ActiveEventLoop, effect: Option<Effect>) {
        let Some(surface) = &self.surface else { return; };
        let window = &surface.window;
        match effect {
            Some(effect @ (Effect::Browse(_) | Effect::BrowseOfflinePackage)) => match browse(window, matches!(effect, Effect::Browse(true)), matches!(effect, Effect::BrowseOfflinePackage)) {
                Ok(Some(path)) => {
                    if matches!(effect, Effect::BrowseOfflinePackage) { self.state.preview_offline(path); return; }
                    match &mut self.state.modal {
                        Some(Modal::New(draft)) => draft.pick_parent(path),
                        Some(Modal::Path { value, .. }) => *value = path.display().to_string(),
                        Some(Modal::Binding { .. }) | None => {}
                    }
                    self.state.modal_error = None;
                }
                Ok(None) => {}
                Err(err) => self.state.modal_error = Some(err),
            },
            Some(Effect::Reveal(path)) => {
                if let Err(err) = reveal(&path) { self.state.notice = err.to_string(); }
            }
            Some(Effect::Minimize) => window.set_minimized(true),
            Some(Effect::Maximize) => window.set_maximized(!window.is_maximized()),
            Some(Effect::Drag) => { let _ = window.drag_window(); }
            Some(Effect::Close) => self.close(event_loop),
            None => {}
        }
    }

    fn close(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.binding_committing() || matches!(&self.state.modal, Some(Modal::New(draft)) if draft.busy) { return; }
        if self.state.online.busy() {
            self.close_after_online = true;
            self.state.cancel_online();
            self.redraw();
        } else { event_loop.exit(); }
    }

    fn resize_edge(&self) -> Option<(ResizeDirection, CursorIcon)> {
        let surface = self.surface.as_ref()?;
        if surface.window.is_maximized() || self.state.modal.is_some() { return None; }
        let pos = self.cursor?;
        let size = surface.window.inner_size();
        let margin = 5.0 * surface.window.scale_factor();
        let x = if pos.x < margin { -1 } else if pos.x >= size.width as f64 - margin { 1 } else { 0 };
        let y = if pos.y < margin { -1 } else if pos.y >= size.height as f64 - margin { 1 } else { 0 };
        Some(match (x, y) {
            (-1, -1) => (ResizeDirection::NorthWest, CursorIcon::NwResize),
            (1, -1) => (ResizeDirection::NorthEast, CursorIcon::NeResize),
            (-1, 1) => (ResizeDirection::SouthWest, CursorIcon::SwResize),
            (1, 1) => (ResizeDirection::SouthEast, CursorIcon::SeResize),
            (-1, 0) => (ResizeDirection::West, CursorIcon::WResize),
            (1, 0) => (ResizeDirection::East, CursorIcon::EResize),
            (0, -1) => (ResizeDirection::North, CursorIcon::NResize),
            (0, 1) => (ResizeDirection::South, CursorIcon::SResize),
            _ => return None,
        })
    }

    fn hit(&self) -> Option<String> {
        let pos = self.cursor?;
        self.layout.as_ref()?.hit(pos.x as f32, pos.y as f32)
    }
}

impl ApplicationHandler for HubWindow {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.surface.is_none() {
            match Surface::new(event_loop) {
                Ok(surface) => { self.surface = Some(surface); self.redraw(); }
                Err(err) => { self.error = Some(err); event_loop.exit(); }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.close(event_loop),
            WindowEvent::RedrawRequested => {
                let Some(surface) = &mut self.surface else { return; };
                let size = surface.window.inner_size();
                if size.width == 0 || size.height == 0 { return; }
                let size = [size.width, size.height];
                let dpi = surface.window.scale_factor() as f32;
                let build = |state: &State, hover: Option<&str>| shell::build(state, size, dpi, hover);
                let mut layout = build(&self.state, self.hover.as_deref());
                self.state.offset = layout.project_offset;
                if let Some(scroll) = &layout.detail_scroll {
                    self.state.detail_offset = scroll.offset;
                    if self.layout.as_ref().is_some_and(|old| old.focused != self.state.focus)
                        && let Some(offset) = scroll.reveal(&self.state.focus, scroll.offset) && offset != scroll.offset
                    {
                        self.state.detail_offset = offset;
                        layout = build(&self.state, self.hover.as_deref());
                    }
                } else if self.state.selected_row().is_none() {
                    self.state.detail_offset = 0;
                }
                let hover = self.cursor.and_then(|pos| layout.hover(pos.x as f32, pos.y as f32));
                if self.hover != hover {
                    self.hover = hover;
                    layout = build(&self.state, self.hover.as_deref());
                }
                if let Some((_, field)) = layout.tree.iter().find(|(_, node)| node.name == layout.focused
                    && matches!(node.kind, me_ui::WidgetKind::TextInput { focused: true, .. }))
                {
                    let rect = field.computed_rect;
                    surface.window.set_ime_cursor_area(PhysicalPosition::new(rect.x, rect.y), PhysicalSize::new(rect.width, rect.height));
                }
                surface.draw(&layout.tree, size);
                self.layout = Some(layout);
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some(position);
                if let Some(surface) = &self.surface { surface.window.set_cursor(self.resize_edge().map_or(CursorIcon::Default, |(_, icon)| icon)); }
                let hover = self.layout.as_ref().and_then(|layout| layout.hover(position.x as f32, position.y as f32));
                if hover == self.hover { return; }
                self.hover = hover;
            }
            WindowEvent::CursorLeft { .. } => { self.cursor = None; self.hover = None; }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Pressed, .. } => {
                if let Some((edge, _)) = self.resize_edge() && let Some(surface) = &self.surface {
                    let _ = surface.window.drag_resize_window(edge);
                    self.down = None;
                    return;
                }
                self.down = self.hit().and_then(|target| {
                    let binding = self.layout.as_ref()?.project_binding(&target);
                    Some((target, binding))
                });
                if self.down.as_ref().is_some_and(|(target, _)| target == "HubDragTitle") {
                    self.state.row_menu = None;
                    self.effect(event_loop, Some(Effect::Drag));
                }
            }
            WindowEvent::MouseInput { button: MouseButton::Left, state: ElementState::Released, .. } => {
                if let Some((target, binding)) = self.down.take() && target != "HubDragTitle" && Some(&target) == self.hit().as_ref()
                    && let Some(layout) = &self.layout && binding == layout.project_binding(&target) {
                    let effect = input::activate_in_layout(&mut self.state, layout, &target);
                    self.effect(event_loop, effect);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let vertical = match delta { MouseScrollDelta::LineDelta(_, y) => y, MouseScrollDelta::PixelDelta(pos) => pos.y as f32 };
                if vertical != 0.0 && let Some(layout) = &self.layout {
                    let detail = self.cursor.is_some_and(|pos| layout.detail_contains(pos.x as f32, pos.y as f32));
                    input::scroll(&mut self.state, layout, detail, vertical < 0.0);
                }
            }
            WindowEvent::ModifiersChanged(mods) => self.mods = mods.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if event.repeat && (self.state.binding_confirmation().is_some() || self.state.focus.starts_with("HubSwitchEngine") || self.state.focus == "HubRollbackEngineBtn")
                    && (matches!(&event.logical_key, Key::Named(NamedKey::Enter | NamedKey::Space)) || matches!(&event.logical_key, Key::Character(value) if value == " "))
                { return; }
                let modal_layout = self.surface.as_ref().filter(|_| matches!(&self.state.modal, Some(Modal::New(_) | Modal::Binding { .. }))
                    || self.layout.as_ref().is_some_and(|layout| layout.new_project_grid.is_some() || layout.project_binding("HubBindingCancel").is_some())).map(|surface| {
                    let size = surface.window.inner_size();
                    shell::build(&self.state, [size.width, size.height], surface.window.scale_factor() as f32, self.hover.as_deref())
                });
                if let Some(layout) = modal_layout.as_ref().or(self.layout.as_ref()) {
                    let effect = input::key(&mut self.state, layout, &event.logical_key, self.mods, event.text.as_deref());
                    self.effect(event_loop, effect);
                }
            }
            WindowEvent::Ime(Ime::Preedit(text, cursor)) if self.state.accepts_text() => {
                self.state.ime.composing = !text.is_empty();
                self.state.ime.preedit = text;
                self.state.ime.cursor_range = cursor;
            }
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.state.ime = me_platform::ImeState::default();
                self.state.edit_text(Some(&text));
            }
            WindowEvent::Ime(Ime::Disabled) | WindowEvent::Focused(false) => {
                self.state.ime = me_platform::ImeState::default();
                self.down = None;
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {}
            _ => return,
        }
        self.redraw();
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.poll() { self.redraw(); }
        if self.close_after_online && !self.state.online.busy() && !self.state.binding_committing() { event_loop.exit(); return; }
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(50)));
    }
}

fn reveal(path: &Path) -> Result<()> {
    #[cfg(windows)]
    let mut process = Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut process = Command::new("open");
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut process = Command::new("xdg-open");
    #[cfg(windows)]
    let shown = path.to_str().map(|_| crate::path_fmt::display_path(path));
    #[cfg(windows)]
    let path = shown.as_deref().map_or(path, Path::new);
    process.arg(path).spawn().map_err(|err| ProjectError::at("RevealFailed", path, err))?;
    Ok(())
}

#[cfg(windows)]
fn browse(window: &Window, folder: bool, offline_package: bool) -> Result<Option<PathBuf>> {
    use windows::Win32::{Foundation::HWND, System::Com::{COINIT_APARTMENTTHREADED, CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::Shell::{FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH}};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let error = |err: windows::core::Error| ProjectError::new("BrowseFailed", err.to_string());
    // The picker and its COM objects stay on the window thread.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(error)?;
        struct Com;
        impl Drop for Com { fn drop(&mut self) { unsafe { CoUninitialize() }; } }
        let _com = Com;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        let mut flags = FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        flags |= if folder { FOS_PICKFOLDERS } else { FOS_FILEMUSTEXIST };
        dialog.SetOptions(flags).map_err(error)?;
        if offline_package {
            use windows::{Win32::UI::Shell::Common::COMDLG_FILTERSPEC, core::w};
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("MEngine offline package"), pszSpec: w!("*.me-engine.zip") }]).map_err(error)?;
        }
        let hwnd = match window.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => Some(HWND(handle.hwnd.get() as *mut _)),
            _ => None,
        };
        if let Err(err) = dialog.Show(hwnd) {
            if err.code().0 as u32 == 0x800704c7 { return Ok(None); }
            return Err(error(err));
        }
        let path = dialog.GetResult().and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).map_err(error)?;
        use std::os::windows::ffi::OsStringExt;
        let value = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(PathBuf::from(value)))
    }
}

#[cfg(not(windows))]
fn browse(_window: &Window, folder: bool, offline_package: bool) -> Result<Option<PathBuf>> {
    use me_platform::dialog::{self, Filter, Kind};
    let (kind, title) = if folder {
        (Kind::Folder, "Choose a folder")
    } else if offline_package {
        (Kind::Open(Some(Filter { label: "MEngine offline package", patterns: &["*.me-engine.zip"] })), "Choose an offline engine package")
    } else {
        (Kind::Open(None), "Choose a file")
    };
    dialog::choose(kind, title).map_err(|error| ProjectError::new("BrowseFailed", error))
}
