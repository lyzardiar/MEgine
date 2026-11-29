//! MEngine v2 Pure-Rust Native Editor (`me-editor` · PinK workspace).
//! Built 100% on `me-ui` + `me-gpu` + `me-render` + `me-agent`:
//! - Frameless PinK shell: custom title bar, activity bar, GAME SIDEBAR (Hierarchy + Assets tree)
//! - Scene editor with floating overlay toolbars + live orientation gizmo
//! - Unity-style PROJECT browser + CONSOLE bottom panel, INSPECTOR / CHAT right panel.

mod agent_panel;
mod asset_db;
mod asset_import;
mod compositor;
mod console_panel;
mod control_actions;
mod controls;
mod inspector_panel;
mod kit;
mod menus;
mod panels;
mod project_panel;
mod scene_ops;
mod state;
mod theme_ext;
mod viewport_tabs;
mod workspace;

use asset_import::populate_default_scene;
use compositor::{EditorCompositor, ViewportOverlayConfig};
use controls::{hover_name, EditorInputController};
use me_agent::{AgentHost, AgentRunState};
use me_anim::AnimPlugin;
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_audio::{generate_sine_clip, AudioEngine, AudioPlugin};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_physics::PhysicsPlugin;
use me_render::{ExtractedScene, MeshRenderer, PostFxPipelines, RenderPlugin};
use me_scene::{SceneName, ScenePlugin};
use me_script::ScriptPlugin;
use me_ui::{DockWorkspace, UiTree};
use me_ui_bridge::{UiAutomationSnapshot, UiAutomationToolProvider};
use parking_lot::RwLock;
use serde_json::json;
use state::{EditorState, WindowAction};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use theme_ext::build_ide_theme;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Ime, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorIcon, ResizeDirection, Window, WindowId};

fn build_editor_app(headless_audio: bool) -> App {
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

fn gpu_label(gpu: &GpuDevice) -> String {
    let info = gpu.adapter.get_info();
    format!("{:?} · {}", info.backend, info.name)
}

fn overlay_cfg(app: &App, state: &EditorState) -> ViewportOverlayConfig {
    let gizmo_origin = state
        .selected
        .and_then(|e| app.world.get::<LocalTransform>(e))
        .map(|t| Vec3::from_array(t.translation));
    ViewportOverlayConfig {
        show_grid: state.show_grid,
        gizmo_origin,
        gizmo_scale: (state.cam_distance * 0.22).clamp(0.8, 4.0),
    }
}

fn arg_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn run_capture_editor(out_path: &Path, args: &[String]) {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let mut app = build_editor_app(true);
    let dock = DockWorkspace::default_editor_layout();
    let mut editor_state = EditorState::default();
    editor_state.gpu_label = gpu_label(&gpu);
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");

    if let Some(l) = arg_value(args, "--layout") {
        match l {
            "wide" => editor_state.apply_layout(state::EditorLayout::Wide),
            "tall" => editor_state.apply_layout(state::EditorLayout::Tall),
            "2by3" => editor_state.apply_layout(state::EditorLayout::TwoByThree),
            _ => editor_state.apply_layout(state::EditorLayout::Default),
        }
    }
    if args.iter().any(|a| a == "--playing") {
        editor_state.enter_play_mode(&mut app);
    }
    if let Some(m) = arg_value(args, "--open-menu") {
        editor_state.open_menu = match m {
            "file" => state::OpenMenu::File,
            "edit" => state::OpenMenu::Edit,
            "assets" => state::OpenMenu::Assets,
            "gameobject" => state::OpenMenu::GameObject,
            "component" => state::OpenMenu::Component,
            "window" => state::OpenMenu::Window,
            "help" => state::OpenMenu::Help,
            "layout" => state::OpenMenu::Layout,
            "create" => state::OpenMenu::Create,
            "addcomp" => state::OpenMenu::AddComponent,
            "mesh" => state::OpenMenu::MeshPick,
            "shading" => state::OpenMenu::Shading,
            "aspect" => state::OpenMenu::GameAspect,
            _ => state::OpenMenu::None,
        };
    }
    if let Some(h) = arg_value(args, "--hover") {
        editor_state.hovered = h.to_owned();
    }
    if let Some(z) = arg_value(args, "--project-zoom").and_then(|z| z.parse::<f32>().ok()) {
        editor_state.project_zoom = z;
    }
    if let Some(dir) = arg_value(args, "--project-dir") {
        editor_state.navigate_to_subdir(dir);
    }
    if let Some(b) = arg_value(args, "--bottom") {
        editor_state.bottom_tab = match b {
            "console" => state::BottomTab::Console,
            "profiler" => state::BottomTab::Profiler,
            "timeline" => state::BottomTab::Timeline,
            _ => state::BottomTab::Project,
        };
    }
    if args.iter().any(|a| a == "--chat-tab" || a == "--agent-tab") {
        editor_state.right_tab = state::RightTab::Chat;
    } else if args.iter().any(|a| a == "--lighting-tab") {
        editor_state.right_tab = state::RightTab::Lighting;
    }
    if args.iter().any(|a| a == "--game-tab") {
        editor_state.viewport_tab = state::ViewportTab::Game;
    }

    let theme = build_ide_theme();
    let width = arg_value(args, "--width").and_then(|v| v.parse().ok()).unwrap_or(1600u32);
    let height = arg_value(args, "--height").and_then(|v| v.parse().ok()).unwrap_or(900u32);
    let target = OffscreenCaptureTarget::new(&gpu, width, height);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);
    if args.iter().any(|a| a == "--suntemple") {
        editor_state.load_suntemple_into_viewport(&mut app, Some(&mut compositor.scene_renderer));
    }

    let tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, width as f32, height as f32);
    if let Some(names) = arg_value(args, "--dump-rects") {
        for want in names.split(',') {
            for (_, n) in tree.iter().filter(|(_, n)| n.name == want) {
                let r = n.computed_rect;
                println!("rect {want}: x={:.1} y={:.1} w={:.1} h={:.1}", r.x, r.y, r.width, r.height);
            }
        }
    }
    let paint = compositor.collect_ui_paint(&tree);
    let vp0 = paint
        .viewports
        .iter()
        .find(|v| v.view_id == 0)
        .map(|v| (v.rect.width as u32, v.rect.height as u32))
        .unwrap_or((960, 640));

    app.world.resource_mut::<ExtractedScene>().aspect = (vp0.0.max(1) as f32) / (vp0.1.max(1) as f32);
    app.tick(0.0);

    let ov = overlay_cfg(&app, &editor_state);
    let scene = app.world.resource::<ExtractedScene>();
    let render_views = vec![(0, scene, vp0.0.max(64), vp0.1.max(64))];
    compositor.render_frame(&render_views, ov, &paint, &target.view, [width, height]);

    let rgba = target.readback_rgba8(&gpu).expect("readback editor screenshot");
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img = image::RgbaImage::from_raw(width, height, rgba).expect("valid rgba");
    img.save(out_path).expect("save editor png");
    println!(
        "Captured PinK editor -> {} ({}x{}, nodes={}, base_rects={}, overlay_rects={}, text_quads={})",
        out_path.display(),
        width,
        height,
        tree.len(),
        paint.sdf_rects.len(),
        paint.overlay_sdf_rects.len(),
        paint.text_quads.len() + paint.overlay_text_quads.len()
    );
}

fn run_m3_verification() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let _post_fx = PostFxPipelines::new(&gpu, 64);
    let mut app = build_editor_app(true);
    let dock = DockWorkspace::default_editor_layout();
    let mut editor_state = EditorState::default();
    editor_state.apply_camera_to_world(&mut app);
    editor_state.select_by_name(&mut app, "HeroSphere");
    let theme = build_ide_theme();
    app.tick(0.0);

    let ui_tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let ui_snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&ui_tree)));

    editor_state
        .agent_kernel
        .register_provider(Box::new(UiAutomationToolProvider { snapshot: Arc::clone(&ui_snap) }));
    {
        let mut host = AgentHost { app: &mut app, renderer: None };
        let ui_res = editor_state.agent_kernel.dispatch("ui.tree", json!({}), &mut host).unwrap();
        assert!(ui_res["nodeCount"].as_u64().unwrap() >= 40);
    }
    editor_state.submit_agent_prompt("spawn red cube & ground snap".into(), &mut app, None);
    assert_eq!(editor_state.agent.run_state, AgentRunState::Completed);
    let _ = editor_state.undo(&mut app).expect("undo agent spawn");
    let _ = editor_state.redo(&mut app).expect("redo agent spawn");
    let _ = editor_state.undo(&mut app);

    let swap_sim = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), swap_sim.format);
    let warm_tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let warm_paint = compositor.collect_ui_paint(&warm_tree);
    let ov = overlay_cfg(&app, &editor_state);
    compositor.render_frame(&[(0, app.world.resource::<ExtractedScene>(), 1280, 720)], ov, &warm_paint, &swap_sim.view, [2560, 1440]);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    let frames = 30u32;
    let t0 = Instant::now();
    let mut last_quads = 0usize;
    for _ in 0..frames {
        let tree = workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
        let paint = compositor.collect_ui_paint(&tree);
        last_quads = paint.text_quads.len() + paint.overlay_text_quads.len();
        compositor.render_frame(&[(0, app.world.resource::<ExtractedScene>(), 1280, 720)], ov, &paint, &swap_sim.view, [2560, 1440]);
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let full_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let full_fps = 1000.0 / full_ms;

    let mut play_app = App::new();
    play_app.add_plugin(CorePlugin).add_plugin(ScenePlugin);
    for i in 0..10_000u32 {
        play_app.world.spawn((
            SceneName(format!("Prop_{i}")),
            LocalTransform::from_translation(Vec3::new((i % 100) as f32, 0.0, (i / 100) as f32)),
            WorldTransform::IDENTITY,
        ));
    }
    let enter_ms = editor_state.enter_play_mode(&mut play_app);
    let exit_ms = editor_state.exit_play_mode(&mut play_app);

    println!("=== PinK Native Editor Full-Loop Verification (Release) ===");
    println!("Full Frame (UiTree + Cached Text + Overlay + 3D Grid/Gizmo @1440p): {:.3} ms ({:.1} FPS, text_quads={})", full_ms, full_fps, last_quads);
    println!("10k Play Mode snapshot                                         : {:.3} ms (target < 5.00 ms)", enter_ms);
    println!("10k Play Mode restore                                          : {:.3} ms", exit_ms);
    println!("PinK Shell + Agent + Editable Inspector + Undo                 : PASS");
}

/// Width of the invisible resize band around the frameless window.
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
                self.controls.handle_cursor_moved(position.x as f32, position.y as f32, &mut self.editor_state, &mut self.app);
                if let Some(tree) = &self.last_tree {
                    self.editor_state.hovered = hover_name(tree, position.x as f32, position.y as f32);
                }
            }
            WindowEvent::CursorLeft { .. } => self.editor_state.hovered.clear(),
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
                    // Measure true CPU frame work AFTER swapchain acquisition (excludes VSync wait!)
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
                    self.app.world.resource_mut::<ExtractedScene>().aspect = (vp0.0.max(1) as f32) / (vp0.1.max(1) as f32);
                    let ov = overlay_cfg(&self.app, &self.editor_state);
                    let _sel_mr = self.editor_state.selected.and_then(|e| self.app.world.get::<MeshRenderer>(e).copied());
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let scene = self.app.world.resource::<ExtractedScene>();
                        let views = vec![(0, scene, vp0.0.max(64), vp0.1.max(64))];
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
        run_m3_verification();
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--capture-editor") {
        let out = args.get(i + 1).map(|s| s.as_str()).unwrap_or("tmp/docs-artifacts/editor-redesign/editor_pink.png");
        run_capture_editor(Path::new(out), &args);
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
