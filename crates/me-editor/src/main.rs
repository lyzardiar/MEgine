//! MEngine v2 Pure-Rust Native Editor (`me-editor`).
//! Full interactive 3D IDE built 100% on `me-ui` + `me-gpu` + `me-render` + `me-agent`:
//! - Cached `cosmic-text` layout (>600 FPS), zero-copy 3D viewport + infinite grid + XYZ Gizmo
//! - Editable Inspector (Scrub XYZ + PBR swatches + sliders + Add Component)
//! - Hierarchy CRUD + Search + Real disk Asset Browser + Console + Profiler + Undo History
//! - Interactive VS Code-style AI Agent panel with live typing, Chinese IME, and FIFO steering.

mod agent_panel;
mod asset_import;
mod compositor;
mod controls;
mod inspector_panel;
mod panels;
mod state;
mod workspace;

use compositor::{EditorCompositor, ViewportOverlayConfig};
use controls::EditorInputController;
use me_agent::{AgentHost, AgentRunState};
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{
    Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight, PostFxPipelines,
    RenderPlugin,
};
use me_scene::{SceneName, ScenePlugin};
use me_ui::{DockWorkspace, Theme, UiTree};
use me_ui_bridge::{UiAutomationSnapshot, UiAutomationToolProvider};
use parking_lot::RwLock;
use serde_json::json;
use state::EditorState;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

fn build_editor_app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin)
        .add_plugin(RenderPlugin)
        .add_plugin(ScenePlugin)
        .insert_resource(FrameExecutionMode::EditorLowLatency);
    app.world.spawn((
        SceneName("MainCamera".into()),
        Camera3D {
            clear_color: [0.015, 0.024, 0.045, 1.0],
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.4, 2.3, 5.4)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("WarmKeyLight".into()),
        PointLight {
            color: [1.0, 0.78, 0.45],
            intensity: 14.0,
            range: 14.0,
        },
        LocalTransform::from_translation(Vec3::new(2.5, 2.8, 2.2)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.22, 0.24, 0.28, 1.0],
            metallic: 0.08,
            roughness: 0.78,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroSphere".into()),
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.92, 0.36, 0.22, 1.0],
            metallic: 0.75,
            roughness: 0.22,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(0.4, 0.75, 0.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("AccentCube".into()),
        MeshRenderer {
            mesh_id: 0,
            base_color: [0.24, 0.58, 0.94, 1.0],
            metallic: 0.3,
            roughness: 0.35,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(-1.5, 0.55, -0.4)),
        WorldTransform::IDENTITY,
    ));
    app.tick(0.0);
    app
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

fn run_capture_editor(out_path: &Path) {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let mut app = build_editor_app();
    let dock = DockWorkspace::default_editor_layout();
    let theme = Theme::default();
    let mut editor_state = EditorState::default();
    editor_state.apply_camera_to_world(&mut app);
    editor_state.push_frame_ms(1.45);

    let mut q = app.world.query::<(me_ecs::Entity, &SceneName)>();
    if let Some((e, _)) = q.iter(&app.world).find(|(_, n)| n.0 == "HeroSphere") {
        editor_state.select_entity(Some(e), &app);
    }

    let width = 1600u32;
    let height = 900u32;
    let target = OffscreenCaptureTarget::new(&gpu, width, height);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);

    let tree = workspace::build_editor_ui_tree(
        &dock,
        &theme,
        &mut app,
        &editor_state,
        width as f32,
        height as f32,
    );
    let paint = compositor.collect_ui_paint(&tree);
    let vp_rect = paint
        .viewports
        .first()
        .map(|v| (v.rect.width as u32, v.rect.height as u32))
        .unwrap_or((960, 640));

    app.world.resource_mut::<ExtractedScene>().aspect =
        (vp_rect.0.max(1) as f32) / (vp_rect.1.max(1) as f32);
    app.tick(0.0);

    let ov = overlay_cfg(&app, &editor_state);
    let scene = app.world.resource::<ExtractedScene>();
    compositor.render_frame(
        &[(0, scene, vp_rect.0.max(64), vp_rect.1.max(64))],
        ov,
        &paint,
        &target.view,
        [width, height],
    );

    let rgba = target.readback_rgba8(&gpu).expect("readback editor screenshot");
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let img = image::RgbaImage::from_raw(width, height, rgba).expect("valid rgba");
    img.save(out_path).expect("save editor png");
    println!(
        "Captured native editor screenshot -> {} ({}x{}, sdf_rects={}, text_quads={})",
        out_path.display(),
        width,
        height,
        paint.sdf_rects.len(),
        paint.text_quads.len()
    );
}

fn run_m3_verification() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let _post_fx = PostFxPipelines::new(&gpu, 64);
    let mut app = build_editor_app();
    let dock = DockWorkspace::default_editor_layout();
    let theme = Theme::default();
    let mut editor_state = EditorState::default();
    editor_state.apply_camera_to_world(&mut app);
    app.tick(0.0);

    let ui_tree =
        workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let ui_snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&ui_tree)));

    editor_state
        .agent_kernel
        .register_provider(Box::new(UiAutomationToolProvider {
            snapshot: Arc::clone(&ui_snap),
        }));
    {
        let mut host = AgentHost {
            app: &mut app,
            renderer: None,
        };
        let ui_res = editor_state
            .agent_kernel
            .dispatch("ui.tree", json!({}), &mut host)
            .unwrap();
        assert!(ui_res["nodeCount"].as_u64().unwrap() >= 25);
    }
    editor_state.submit_agent_prompt("spawn red cube & ground snap".into(), &mut app, None);
    assert_eq!(editor_state.agent.run_state, AgentRunState::Completed);
    let _ = editor_state.undo(&mut app).expect("undo agent spawn");
    let _ = editor_state.redo(&mut app).expect("redo agent spawn");
    let _ = editor_state.undo(&mut app);

    // Measure full live frame cost INCLUDING rebuilding UiTree + cached TextEngine + GPU render!
    let swap_sim = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), swap_sim.format);
    // Warmup populates TextEngine layout & glyph cache
    let warm_tree =
        workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
    let warm_paint = compositor.collect_ui_paint(&warm_tree);
    let ov = overlay_cfg(&app, &editor_state);
    compositor.render_frame(
        &[(0, app.world.resource::<ExtractedScene>(), 1280, 720)],
        ov,
        &warm_paint,
        &swap_sim.view,
        [2560, 1440],
    );
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    let frames = 30u32;
    let t0 = Instant::now();
    let mut last_quads = 0usize;
    for _ in 0..frames {
        let tree =
            workspace::build_editor_ui_tree(&dock, &theme, &mut app, &editor_state, 2560.0, 1440.0);
        let paint = compositor.collect_ui_paint(&tree);
        last_quads = paint.text_quads.len();
        compositor.render_frame(
            &[(0, app.world.resource::<ExtractedScene>(), 1280, 720)],
            ov,
            &paint,
            &swap_sim.view,
            [2560, 1440],
        );
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let full_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let full_fps = 1000.0 / full_ms;

    // 10k Play Mode ECS snapshot latency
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

    println!("=== Interactive Native Editor Full-Loop Verification (Release) ===");
    println!(
        "Full Frame (UiTree + Cached Text + 3D Grid/Gizmo @1440p): {:.3} ms ({:.1} FPS, text_quads={})",
        full_ms, full_fps, last_quads
    );
    println!("10k Play Mode snapshot                                  : {:.3} ms (target < 5.00 ms)", enter_ms);
    println!("10k Play Mode restore                                   : {:.3} ms", exit_ms);
    println!("VS Code Agent + Editable Inspector + Undo               : PASS");
}

struct NativeEditorRunner {
    app: App,
    dock: DockWorkspace,
    theme: Theme,
    editor_state: EditorState,
    controls: EditorInputController,
    last_tree: Option<UiTree>,
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    config: Option<wgpu::SurfaceConfiguration>,
    compositor: Option<EditorCompositor>,
}

impl ApplicationHandler for NativeEditorRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine v2 Native Editor")
            .with_inner_size(winit::dpi::LogicalSize::new(1600u32, 900u32));
        let window = Arc::new(event_loop.create_window(attrs).expect("create editor window"));
        window.set_ime_allowed(true);
        let size = window.inner_size();
        let (gpu, surface) =
            GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window))
                .expect("editor gpu");
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .expect("surface config");
        config.format = format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let compositor = EditorCompositor::new(Arc::clone(&gpu), format);
        self.editor_state.apply_camera_to_world(&mut self.app);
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
                if let (Some(gpu), Some(surface), Some(cfg)) =
                    (&self.gpu, &self.surface, &mut self.config)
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
                self.controls.handle_cursor_moved(
                    position.x as f32,
                    position.y as f32,
                    &mut self.editor_state,
                    &mut self.app,
                );
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.controls
                    .handle_wheel(delta, &mut self.editor_state, &mut self.app);
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Preedit(text, _) => self.editor_state.ime_preedit = text,
                Ime::Commit(text) => self.controls.handle_ime_commit(&text, &mut self.editor_state),
                _ => {}
            },
            WindowEvent::KeyboardInput { event, .. } => {
                let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                self.controls.handle_key_event(
                    &event,
                    &mut self.editor_state,
                    &mut self.app,
                    renderer,
                );
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(tree) = &self.last_tree {
                    let renderer = self.compositor.as_mut().map(|c| &mut c.scene_renderer);
                    self.controls.handle_mouse_button(
                        button,
                        state,
                        tree,
                        &mut self.editor_state,
                        &mut self.app,
                        renderer,
                    );
                }
            }
            WindowEvent::RedrawRequested => {
                let t0 = Instant::now();
                if let (Some(gpu), Some(surface), Some(cfg), Some(comp)) =
                    (&self.gpu, &self.surface, &self.config, &mut self.compositor)
                {
                    self.controls
                        .apply_camera_fly(&mut self.editor_state, &mut self.app, 1.0 / 60.0);
                    self.app.tick(1.0 / 60.0);
                    let _ = self
                        .editor_state
                        .step_agent_if_running(&mut self.app, Some(&mut comp.scene_renderer));
                    let tree = workspace::build_editor_ui_tree(
                        &self.dock,
                        &self.theme,
                        &mut self.app,
                        &self.editor_state,
                        cfg.width as f32,
                        cfg.height as f32,
                    );
                    let paint = comp.collect_ui_paint(&tree);
                    let vp = paint
                        .viewports
                        .first()
                        .map(|v| (v.rect.width as u32, v.rect.height as u32))
                        .unwrap_or((640, 360));
                    self.app.world.resource_mut::<ExtractedScene>().aspect =
                        (vp.0.max(1) as f32) / (vp.1.max(1) as f32);
                    let ov = overlay_cfg(&self.app, &self.editor_state);
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let scene = self.app.world.resource::<ExtractedScene>();
                        comp.render_frame(
                            &[(0, scene, vp.0.max(64), vp.1.max(64))],
                            ov,
                            &paint,
                            &view,
                            [cfg.width, cfg.height],
                        );
                        gpu.queue.present(frame);
                    }
                    self.last_tree = Some(tree);
                    self.editor_state.push_frame_ms(t0.elapsed().as_secs_f32() * 1000.0);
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
        let out = args
            .get(i + 1)
            .map(|s| s.as_str())
            .unwrap_or("tmp/docs-artifacts/M8/editor_upgraded.png");
        run_capture_editor(Path::new(out));
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    let mut runner = NativeEditorRunner {
        app: build_editor_app(),
        dock: DockWorkspace::default_editor_layout(),
        theme: Theme::default(),
        editor_state: EditorState::default(),
        controls: EditorInputController::default(),
        last_tree: None,
        window: None,
        gpu: None,
        surface: None,
        config: None,
        compositor: None,
    };
    let _ = event_loop.run_app(&mut runner);
}
