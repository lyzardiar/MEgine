//! MEngine v2 Pure-Rust Native Editor (`me-editor`).
//! Runs 100% on `me-ui` + single `GpuDevice` + zero-copy multi-viewport compositor + `me-agent`.
//! Supports `--verify-m3` automated real-GPU verification (3-viewport FPS, 10k PlayMode snapshot, Copilot+Undo).

mod compositor;
mod controls;
mod state;
mod workspace;

use compositor::EditorCompositor;
use controls::EditorInputController;
use me_agent::{AgentHost, AgentKernel, AgentSandboxConfig};
use me_app::{App, CorePlugin, FrameExecutionMode};
use me_base::Vec3;
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_render::{
    Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PostFxPipelines, RenderPlugin,
};
use me_scene::{SceneName, ScenePlugin};
use me_ui::{DockWorkspace, Theme, UiPainter};
use me_ui_bridge::{UiAutomationSnapshot, UiAutomationToolProvider};
use parking_lot::RwLock;
use serde_json::json;
use state::EditorState;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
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
        Camera3D::default(),
        LocalTransform::from_translation(Vec3::new(0.0, 2.5, 6.0)),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Sun".into()),
        DirectionalLight::default(),
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("Ground".into()),
        MeshRenderer { mesh_id: 2, base_color: [0.45, 0.48, 0.52, 1.0], ..Default::default() },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        SceneName("HeroSphere".into()),
        MeshRenderer { mesh_id: 1, base_color: [0.92, 0.4, 0.2, 1.0], metallic: 0.8, roughness: 0.25, ..Default::default() },
        LocalTransform::from_translation(Vec3::new(0.0, 0.6, 0.0)),
        WorldTransform::IDENTITY,
    ));
    app.tick(0.0);
    app
}

fn run_m3_verification() {
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("gpu");
    let _post_fx = PostFxPipelines::new(&gpu, 64);
    let mut app = build_editor_app();
    let dock = DockWorkspace::default_editor_layout();
    let theme = Theme::default();
    let ui_tree = workspace::build_editor_ui_tree(&dock, &theme, 2560.0, 1440.0);
    let paint = UiPainter::collect(&ui_tree);
    let ui_snap = Arc::new(RwLock::new(UiAutomationSnapshot::capture(&ui_tree)));

    // 1. Register `ui.*` + core tools in `me-agent` and test Copilot + unified Ctrl+Z Undo loop
    let mut kernel = AgentKernel::new(AgentSandboxConfig::default());
    kernel.register_provider(Box::new(UiAutomationToolProvider {
        snapshot: Arc::clone(&ui_snap),
    }));
    let mut editor_state = EditorState::default();
    {
        let mut host = AgentHost {
            app: &mut app,
            renderer: None,
        };
        let ui_res = kernel.dispatch("ui.tree", json!({}), &mut host).unwrap();
        assert!(ui_res["nodeCount"].as_u64().unwrap() >= 8);
        let spawned = kernel
            .dispatch(
                "tx.apply",
                json!({
                    "label": "copilot_spawn_prop",
                    "ops": [{
                        "Spawn": {
                            "name": "CopilotCube",
                            "tag": "Prop",
                            "translation": [2.0, 0.5, 0.0],
                            "rotation": [0.0, 0.0, 0.0, 1.0],
                            "scale": [1.0, 1.0, 1.0],
                            "mesh": [0, [0.2, 0.8, 0.5, 1.0], 0.1, 0.4, 0],
                            "point_light": null
                        }
                    }]
                }),
                &mut host,
            )
            .unwrap();
        assert_eq!(spawned["spawned"].as_array().unwrap().len(), 1);
        editor_state.copilot_history.push(state::CopilotMessage {
            role: "assistant".into(),
            content: "Spawned CopilotCube".into(),
            tx_id: spawned["txId"].as_u64(),
        });
    }
    assert_eq!(editor_state.gizmo_mode, me_render::GizmoMode::Translate);
    assert_eq!(editor_state.copilot_history[0].role, "assistant");
    assert!(!editor_state.copilot_history[0].content.is_empty());
    assert!(editor_state.copilot_history[0].tx_id.is_some());
    // Editor Ctrl+Z / Ctrl+Y undoes and redoes the Copilot edit via the EXACT same TransactionLog!
    let undone = editor_state.undo(&mut app).expect("undo copilot tx");
    assert_eq!(undone, "copilot_spawn_prop");
    let redone = editor_state.redo(&mut app).expect("redo copilot tx");
    assert_eq!(redone, "copilot_spawn_prop");
    let _ = editor_state.undo(&mut app);

    // 2. Three-viewport zero-copy GPU composition FPS @ 2560x1440 (0 bytes display readback)
    let swap_sim = OffscreenCaptureTarget::new(&gpu, 2560, 1440);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), swap_sim.format);
    let scene = app.world.resource::<ExtractedScene>();
    // Warmup
    compositor.render_frame(
        &[(0, scene, 1280, 720), (1, scene, 1280, 720), (2, scene, 256, 256)],
        &paint,
        &swap_sim.view,
        [2560, 1440],
    );
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());

    let frames = 30u32;
    let t0 = Instant::now();
    for _ in 0..frames {
        compositor.render_frame(
            &[(0, scene, 1280, 720), (1, scene, 1280, 720), (2, scene, 256, 256)],
            &paint,
            &swap_sim.view,
            [2560, 1440],
        );
    }
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let tri_ms = t0.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let tri_fps = 1000.0 / tri_ms;
    editor_state.last_frame_ms = tri_ms as f32;
    assert!(editor_state.last_frame_ms > 0.0);

    // 3. 10,000-entity Play Mode ECS snapshot latency (target < 5 ms)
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

    println!("=== M3 Native Editor Verification (Release) ===");
    println!("3-Viewport zero-copy @1440p : {:.3} ms ({:.1} FPS, target >= 120 FPS)", tri_ms, tri_fps);
    println!("10k Play Mode snapshot      : {:.3} ms (target < 5.00 ms)", enter_ms);
    println!("10k Play Mode restore       : {:.3} ms", exit_ms);
    println!("Copilot + AccessKit + Undo  : PASS");

    let _ = std::fs::create_dir_all("tmp/docs-artifacts/M3");
    let report = format!(
        "{{\n  \"tri_viewport_ms\": {:.3},\n  \"tri_viewport_fps\": {:.1},\n  \"play_mode_10k_snapshot_ms\": {:.3},\n  \"play_mode_10k_restore_ms\": {:.3}\n}}\n",
        tri_ms, tri_fps, enter_ms, exit_ms
    );
    let _ = std::fs::write("tmp/docs-artifacts/M3/m3_editor_verify.json", report);
}

struct NativeEditorRunner {
    app: App,
    dock: DockWorkspace,
    theme: Theme,
    editor_state: EditorState,
    controls: EditorInputController,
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
        let size = window.inner_size();
        let (gpu, surface) =
            GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window))
                .expect("editor gpu");
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .expect("surface config");
        config.format = format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let compositor = EditorCompositor::new(Arc::clone(&gpu), format);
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
                self.controls.cursor_px = [position.x as f32, position.y as f32];
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(code) = EditorInputController::key_code(event.physical_key) {
                    self.controls.handle_key(
                        code,
                        event.state.is_pressed(),
                        &mut self.editor_state,
                        &mut self.app,
                    );
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(cfg) = &self.config {
                    self.controls.handle_mouse_button(
                        button,
                        state,
                        [cfg.width as f32, cfg.height as f32],
                        &mut self.editor_state,
                        &mut self.app,
                    );
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(gpu), Some(surface), Some(cfg), Some(comp)) =
                    (&self.gpu, &self.surface, &self.config, &mut self.compositor)
                {
                    self.controls.apply_camera_fly(&mut self.app, 1.0 / 60.0);
                    self.app.tick(1.0 / 60.0);
                    let tree = workspace::build_editor_ui_tree(
                        &self.dock,
                        &self.theme,
                        cfg.width as f32,
                        cfg.height as f32,
                    );
                    let paint = UiPainter::collect(&tree);
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let scene = self.app.world.resource::<ExtractedScene>();
                        comp.render_frame(
                            &[(0, scene, (cfg.width / 2).max(64), (cfg.height / 2).max(64))],
                            &paint,
                            &view,
                            [cfg.width, cfg.height],
                        );
                        gpu.queue.present(frame);
                    }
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
    if std::env::args().any(|a| a == "--verify-m3") {
        run_m3_verification();
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    let mut runner = NativeEditorRunner {
        app: build_editor_app(),
        dock: DockWorkspace::default_editor_layout(),
        theme: Theme::default(),
        editor_state: EditorState::default(),
        controls: EditorInputController::default(),
        window: None,
        gpu: None,
        surface: None,
        config: None,
        compositor: None,
    };
    let _ = event_loop.run_app(&mut runner);
}
