//! MEngine v2 Pure-Rust Native Editor (`me-editor` · Unity × PinK workspace).
//! Built 100% on `me-ui` + `me-gpu` + `me-render` + `me-physics` + `me-audio` + `me-anim` + `me-agent`.

mod agent_panel;
mod asset_db;
mod asset_import;
mod color_picker;
mod compositor;
mod console_panel;
mod control_actions;
mod controls;
mod gizmo_drag;
mod headless;
mod insp_widgets;
mod inspector_actions;
mod inspector_components;
mod inspector_panel;
mod keyboard;
mod kit;
mod lighting_panel;
mod menus;
mod modal_windows;
mod panels;
mod profiler_panel;
mod project_panel;
mod scene_camera;
mod scene_ops;
mod state;
mod theme_ext;
mod timeline_panel;
mod tool_actions;
mod viewport_tabs;
mod workspace;

use asset_import::populate_default_scene;
use compositor::{EditorCompositor, ViewportOverlayConfig};
use controls::{hover_name, EditorInputController};
use me_anim::AnimPlugin;
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_audio::{generate_sine_clip, AudioEngine, AudioPlugin};
use me_base::{Quat, Vec4};
use me_ecs::WorldTransform;
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_physics::PhysicsPlugin;
use me_render::{
    Camera3D, DirectionalLight, ExtractedScene, GizmoMode, MeshRenderer, PointLight, RenderPlugin,
};
use me_scene::ScenePlugin;
use me_script::ScriptPlugin;
use me_ui::{DockWorkspace, UiTree};
use state::{EditorState, WindowAction};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use theme_ext::build_ide_theme;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

pub(crate) fn build_editor_app(headless_audio: bool) -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(ScenePlugin)
        .add_plugin(PhysicsPlugin)
        .add_plugin(AudioPlugin { headless: headless_audio })
        .add_plugin(AnimPlugin)
        .add_plugin(ScriptPlugin)
        .insert_resource(FrameExecutionMode::EditorLowLatency);
    if let Some(mut audio) = app.world.get_non_send_mut::<AudioEngine>() {
        audio.register_clip("chime", generate_sine_clip(523.25, 0.25, 48_000));
        audio.register_clip("beep", generate_sine_clip(440.0, 0.15, 48_000));
    }
    populate_default_scene(&mut app);
    app
}

pub(crate) fn gpu_label(gpu: &GpuDevice) -> String {
    let info = gpu.adapter.get_info();
    format!("{:?} · {}", info.backend, info.name)
}

pub(crate) fn overlay_cfg(app: &App, state: &EditorState) -> ViewportOverlayConfig {
    if state.viewport_tab == state::ViewportTab::Game {
        return ViewportOverlayConfig {
            show_grid: false,
            show_gizmos: state.game_show_gizmos,
            gizmo_mode: GizmoMode::View,
            ..Default::default()
        };
    }
    let sel = state.selected.filter(|e| app.world.get_entity(*e).is_ok());
    let gizmo_origin = sel
        .and_then(|e| app.world.get::<WorldTransform>(e))
        .map(|wt| wt.translation());
    let gizmo_rotation = sel
        .map(|e| state.gizmo_basis_rotation(app, e))
        .unwrap_or(Quat::IDENTITY);
    let selection_model = sel
        .filter(|e| app.world.get::<MeshRenderer>(*e).is_some())
        .and_then(|e| app.world.get::<WorldTransform>(e))
        .map(|wt| wt.to_mat4());
    let point_light_gizmo = sel.and_then(|e| {
        let pl = app.world.get::<PointLight>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        Some((wt.translation(), pl.range))
    });
    let dir_light_gizmo = sel.and_then(|e| {
        let _dl = app.world.get::<DirectionalLight>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        let dir = (wt.to_mat4() * Vec4::new(0.0, 0.0, -1.0, 0.0)).truncate();
        Some((wt.translation(), dir))
    });
    let camera_frustum = sel.and_then(|e| {
        let cam = app.world.get::<Camera3D>(e)?;
        let wt = app.world.get::<WorldTransform>(e)?;
        Some((wt.to_mat4(), cam.fov_y_degrees, 16.0 / 9.0))
    });
    ViewportOverlayConfig {
        show_grid: state.show_grid,
        show_gizmos: state.show_gizmos,
        gizmo_mode: state.gizmo_mode,
        gizmo_origin,
        gizmo_rotation,
        gizmo_scale: gizmo_drag::gizmo_scale(state),
        active_axis: state.hovered_gizmo_axis,
        selection_model,
        point_light_gizmo,
        dir_light_gizmo,
        camera_frustum,
    }
}

/// Build the `ExtractedScene` for the currently active viewport tab:
/// `Scene` uses the independent editor camera and hides `hidden_entities`;
/// `Game` renders through `MainCamera`. Both skip `SceneActive(false)` entities.
pub(crate) fn active_viewport_scene(app: &App, state: &EditorState, aspect: f32) -> ExtractedScene {
    let mut scene = app.world.resource::<ExtractedScene>().clone();
    let is_scene = state.viewport_tab == state::ViewportTab::Scene;
    scene.draws.retain(|d| {
        if !EditorState::is_entity_active(app, d.entity) {
            return false;
        }
        if is_scene && state.hidden_entities.contains(&d.entity.to_bits()) {
            return false;
        }
        true
    });
    if is_scene {
        scene.camera = state.build_scene_camera(aspect);
    }
    scene
}

const RESIZE_BAND: f64 = 5.0;

struct NativeEditorRunner {
    app: App,
    dock: DockWorkspace,
    editor_state: EditorState,
    controls: EditorInputController,
    last_tree: Option<UiTree>,
    last_frame_instant: Instant,
    cursor_phys: (f64, f64),
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    compositor: Option<EditorCompositor>,
}

impl NativeEditorRunner {
    fn resize_direction(&self) -> Option<ResizeDirection> {
        let w = self.window.as_ref()?;
        if w.is_maximized() {
            return None;
        }
        let size = w.inner_size();
        let (x, y) = self.cursor_phys;
        let (wf, hf) = (size.width as f64, size.height as f64);
        let (l, r, t, b) = (x < RESIZE_BAND, x > wf - RESIZE_BAND, y < RESIZE_BAND, y > hf - RESIZE_BAND);
        Some(match (l, r, t, b) {
            (true, _, true, _) => ResizeDirection::NorthWest,
            (_, true, true, _) => ResizeDirection::NorthEast,
            (true, _, _, true) => ResizeDirection::SouthWest,
            (_, true, _, true) => ResizeDirection::SouthEast,
            (true, _, _, _) => ResizeDirection::West,
            (_, true, _, _) => ResizeDirection::East,
            (_, _, true, _) => ResizeDirection::North,
            (_, _, _, true) => ResizeDirection::South,
            _ => return None,
        })
    }

    fn apply_window_action(&mut self, event_loop: &ActiveEventLoop) {
        let Some(action) = self.editor_state.window_action.take() else { return };
        let Some(w) = &self.window else { return };
        match action {
            WindowAction::Minimize => w.set_minimized(true),
            WindowAction::ToggleMaximize => w.set_maximized(!w.is_maximized()),
            WindowAction::Close => event_loop.exit(),
            WindowAction::Drag => {
                let _ = w.drag_window();
            }
        }
    }
}

impl ApplicationHandler for NativeEditorRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine")
            .with_decorations(false)
            .with_inner_size(winit::dpi::LogicalSize::new(1600u32, 900u32));
        let window = Arc::new(event_loop.create_window(attrs).expect("create editor window"));
        window.set_ime_allowed(true);
        let size = window.inner_size();
        let (gpu, surface) = GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window)).expect("editor gpu");
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else if caps.present_modes.contains(&wgpu::PresentMode::Immediate) {
            wgpu::PresentMode::Immediate
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).expect("surface config");
        config.format = format;
        config.present_mode = present_mode;
        surface.configure(&gpu.device, &config);
        let compositor = EditorCompositor::new(Arc::clone(&gpu), format);
        self.editor_state.gpu_label = gpu_label(&gpu);
        self.editor_state.apply_camera_to_world(&mut self.app);
        self.editor_state.select_by_name(&mut self.app, "HeroSphere");
        self.last_frame_instant = Instant::now();
        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.config = Some(config);
        self.compositor = Some(compositor);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let (Some(gpu), Some(surface), Some(cfg)) = (&self.gpu, &self.surface, &mut self.config)
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    cfg.width = new_size.width;
                    cfg.height = new_size.height;
                    surface.configure(&gpu.device, cfg);
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.controls.modifiers = mods.state();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor_phys = (position.x, position.y);
                let icon = match self.resize_direction() {
                    Some(ResizeDirection::East | ResizeDirection::West) => CursorIcon::EwResize,
                    Some(ResizeDirection::North | ResizeDirection::South) => CursorIcon::NsResize,
                    Some(ResizeDirection::NorthWest | ResizeDirection::SouthEast) => CursorIcon::NwseResize,
                    Some(ResizeDirection::NorthEast | ResizeDirection::SouthWest) => CursorIcon::NeswResize,
                    None => {
                        let over = self.last_tree.as_ref().map(|t| hover_name(t, position.x as f32, position.y as f32)).unwrap_or_default();
                        if over == "Splitter_Left" || over == "Splitter_Insp" {
                            CursorIcon::ColResize
                        } else if over == "Splitter_LeftV" || over == "Splitter_Bottom" {
                            CursorIcon::RowResize
                        } else {
                            CursorIcon::Default
                        }
                    }
                };
                if let Some(w) = &self.window {
                    w.set_cursor(icon);
                }
                self.controls.handle_cursor_moved(
                    position.x as f32,
                    position.y as f32,
                    self.last_tree.as_ref(),
                    &mut self.editor_state,
                    &mut self.app,
                );
                if let Some(tree) = &self.last_tree {
                    self.editor_state.hovered = hover_name(tree, position.x as f32, position.y as f32);
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.editor_state.hovered.clear();
                self.editor_state.hovered_gizmo_axis = None;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.controls.handle_wheel(delta, self.last_tree.as_ref(), &mut self.editor_state, &mut self.app);
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, _) => self.editor_state.ime_preedit = text,
                Ime::Commit(text) => self.controls.handle_ime_commit(&text, &mut self.editor_state),
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                self.controls.handle_key_event(&event, &mut self.editor_state, &mut self.app, renderer);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if state == ElementState::Pressed
                    && button == MouseButton::Left
                    && let Some(dir) = self.resize_direction()
                    && let Some(w) = &self.window
                {
                    let _ = w.drag_resize_window(dir);
                    return;
                }
                if let Some(tree) = &self.last_tree {
                    let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                    self.controls.handle_mouse_button(button, state, tree, &mut self.editor_state, &mut self.app, renderer);
                }
                self.apply_window_action(event_loop);
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let frame_dt_ms = (now - self.last_frame_instant).as_secs_f32() * 1000.0;
                self.last_frame_instant = now;
                let dt_sec = (frame_dt_ms * 0.001).clamp(0.001, 0.05);

                if let (Some(gpu), Some(surface), Some(cfg), Some(comp)) = (&self.gpu, &self.surface, &self.config, &mut self.compositor) {
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    let cpu_t0 = Instant::now();
                    self.controls.apply_camera_fly(&mut self.editor_state, &mut self.app, dt_sec);
                    if self.editor_state.is_playing && !self.editor_state.is_paused {
                        self.app.tick(dt_sec * self.editor_state.time_scale.clamp(0.0, 4.0));
                    } else {
                        self.app.tick_edit_only();
                    }
                    let _ = self.editor_state.step_agent_if_running(&mut self.app, Some(&mut comp.scene_renderer));
                    let theme = build_ide_theme();
                    let tree = workspace::build_editor_ui_tree(&self.dock, &theme, &mut self.app, &self.editor_state, cfg.width as f32, cfg.height as f32);
                    let paint = comp.collect_ui_paint(&tree);
                    let vp0 = paint
                        .viewports
                        .iter()
                        .find(|v| v.view_id == 0)
                        .map(|v| (v.rect.width as u32, v.rect.height as u32))
                        .unwrap_or((640, 360));
                    let aspect = (vp0.0.max(1) as f32) / (vp0.1.max(1) as f32);
                    self.app.world.resource_mut::<ExtractedScene>().aspect = aspect;
                    let ov = overlay_cfg(&self.app, &self.editor_state);
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let scene = active_viewport_scene(&self.app, &self.editor_state, aspect);
                        let prev_slot = paint.viewports.iter().find(|v| v.view_id == 1);
                        let prev_scene = prev_slot.map(|s| {
                            let pa = (s.rect.width / s.rect.height.max(1.0)).max(0.25);
                            let mr = self.editor_state.inspected_entity().and_then(|e| self.app.world.get::<MeshRenderer>(e).copied());
                            ExtractedScene::material_preview(mr, pa)
                        });
                        let mut views: Vec<(u32, &ExtractedScene, u32, u32)> = vec![(0, &scene, vp0.0.max(64), vp0.1.max(64))];
                        if let (Some(slot), Some(ps)) = (prev_slot, prev_scene.as_ref()) {
                            views.push((1, ps, (slot.rect.width as u32).max(64), (slot.rect.height as u32).max(64)));
                        }
                        comp.render_frame(&views, ov, &paint, &view, [cfg.width, cfg.height]);
                        let cpu_ms = cpu_t0.elapsed().as_secs_f32() * 1000.0;
                        gpu.queue.present(frame);
                        self.editor_state.record_frame_timing(cpu_ms, frame_dt_ms);
                    }
                    self.last_tree = Some(tree);
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() {
    me_base::init_telemetry(true);
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--verify-m3") {
        headless::run_m3_verification();
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--capture-editor") {
        let out = args.get(i + 1).map(|s| s.as_str()).unwrap_or("tmp/docs-artifacts/unity-align/editor.png");
        headless::run_capture_editor(Path::new(out), &args);
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    let mut runner = NativeEditorRunner {
        app: build_editor_app(false),
        dock: DockWorkspace::default_editor_layout(),
        editor_state: EditorState::default(),
        controls: EditorInputController::default(),
        last_tree: None,
        last_frame_instant: Instant::now(),
        cursor_phys: (0.0, 0.0),
        window: None,
        gpu: None,
        surface: None,
        config: None,
        compositor: None,
    };
    let _ = event_loop.run_app(&mut runner);
}
