//! MEngine v2 Desktop Player (`me-player`).
//! Supports `--headless-capture <png_path>` for automated CI/M1 visual verification and
//! native Windows DX12 `winit` interactive playback.

use me_app::{App, CorePlugin};
use me_base::{Quat, Vec3};
use me_ecs::{LocalTransform, WorldTransform};
use me_gpu::{wgpu, GpuDevice, GpuDeviceConfig};
use me_render::{
    Camera3D, DebugViewMode, DirectionalLight, ExtractedScene, MeshRenderer, PointLight,
    RenderPlugin, SceneRenderer,
};
use std::sync::Arc;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

fn build_demo_app() -> App {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(RenderPlugin);

    // Camera looking at origin from (3.2, 2.2, 5.2)
    let eye = Vec3::new(3.2, 2.2, 5.2);
    let rot = Quat::from_rotation_y(0.55) * Quat::from_rotation_x(-0.35);
    app.world.spawn((
        Camera3D::default(),
        LocalTransform::from_trs(eye, rot, Vec3::ONE),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        DirectionalLight {
            color: [1.0, 0.95, 0.85],
            intensity: 3.5,
            cast_shadows: true,
        },
        LocalTransform::from_trs(
            Vec3::ZERO,
            Quat::from_rotation_y(-0.6) * Quat::from_rotation_x(-0.85),
            Vec3::ONE,
        ),
        WorldTransform::IDENTITY,
    ));
    app.world.spawn((
        PointLight {
            color: [0.3, 0.65, 1.0],
            intensity: 14.0,
            range: 10.0,
        },
        LocalTransform::from_translation(Vec3::new(-2.2, 1.8, 2.0)),
        WorldTransform::IDENTITY,
    ));
    // Ground plane
    app.world.spawn((
        MeshRenderer {
            mesh_id: 2,
            base_color: [0.42, 0.44, 0.48, 1.0],
            metallic: 0.05,
            roughness: 0.75,
            ..Default::default()
        },
        LocalTransform::IDENTITY,
        WorldTransform::IDENTITY,
    ));
    // PBR metallic sphere
    app.world.spawn((
        MeshRenderer {
            mesh_id: 1,
            base_color: [0.92, 0.42, 0.22, 1.0],
            metallic: 0.85,
            roughness: 0.22,
            ..Default::default()
        },
        LocalTransform::from_translation(Vec3::new(-1.0, 0.6, 0.0)),
        WorldTransform::IDENTITY,
    ));
    // Stylized Toon cube
    app.world.spawn((
        MeshRenderer {
            mesh_id: 0,
            base_color: [0.25, 0.75, 0.92, 1.0],
            metallic: 0.1,
            roughness: 0.4,
            shading_model: 1,
            ..Default::default()
        },
        LocalTransform::from_trs(
            Vec3::new(1.2, 0.55, 0.2),
            Quat::from_rotation_y(0.45),
            Vec3::ONE,
        ),
        WorldTransform::IDENTITY,
    ));
    app
}

struct PlayerWindowApp {
    app: App,
    window: Option<Arc<Window>>,
    gpu: Option<Arc<GpuDevice>>,
    surface: Option<wgpu::Surface<'static>>,
    surface_config: Option<wgpu::SurfaceConfiguration>,
    renderer: Option<SceneRenderer>,
}

impl ApplicationHandler for PlayerWindowApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("MEngine v2 Player")
            .with_inner_size(winit::dpi::LogicalSize::new(1280u32, 720u32));
        let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let size = window.inner_size();
        let (gpu, surface) =
            GpuDevice::new_for_surface(GpuDeviceConfig::default(), Arc::clone(&window))
                .expect("init surface gpu");
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .expect("surface supported by adapter");
        config.format = format;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);
        let renderer = SceneRenderer::new(Arc::clone(&gpu), format);

        self.window = Some(window);
        self.gpu = Some(gpu);
        self.surface = Some(surface);
        self.surface_config = Some(config);
        self.renderer = Some(renderer);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(new_size) => {
                if let (Some(gpu), Some(surface), Some(cfg)) =
                    (&self.gpu, &self.surface, &mut self.surface_config)
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    cfg.width = new_size.width;
                    cfg.height = new_size.height;
                    surface.configure(&gpu.device, cfg);
                }
            }
            WindowEvent::RedrawRequested => {
                if let (Some(gpu), Some(surface), Some(cfg), Some(renderer)) =
                    (&self.gpu, &self.surface, &self.surface_config, &mut self.renderer)
                {
                    self.app.world.resource_mut::<ExtractedScene>().aspect =
                        cfg.width as f32 / cfg.height.max(1) as f32;
                    self.app.tick(1.0 / 60.0);
                    let frame_opt = match surface.get_current_texture() {
                        wgpu::CurrentSurfaceTexture::Success(f)
                        | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                        _ => None,
                    };
                    if let Some(frame) = frame_opt {
                        let view = frame.texture.create_view(&Default::default());
                        let scene = self.app.world.resource::<ExtractedScene>();
                        renderer.render_to_view(scene, &view, cfg.width, cfg.height, cfg.format);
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
    me_base::init_telemetry(false);
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--headless-capture") {
        let out_path = args
            .get(pos + 1)
            .cloned()
            .unwrap_or_else(|| "tmp/docs-artifacts/M1/player_pbr.png".to_owned());
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("headless gpu");
        let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
        let mut app = build_demo_app();
        app.world.resource_mut::<ExtractedScene>().aspect = 1280.0 / 720.0;
        app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Lit;
        app.tick(1.0 / 60.0);

        let scene = app.world.resource::<ExtractedScene>();
        let (rgba, stats) = renderer
            .render_headless_capture(scene, 1280, 720)
            .expect("headless capture");
        if let Some(parent) = std::path::Path::new(&out_path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(&out_path, &rgba, 1280, 720, image::ColorType::Rgba8)
            .expect("save png");
        println!(
            "me-player headless capture OK -> {out_path} (draws={}, mean_luma={:.3})",
            stats.draw_count, stats.mean_luma
        );
        return;
    }

    let event_loop = EventLoop::new().expect("event loop");
    let mut runner = PlayerWindowApp {
        app: build_demo_app(),
        window: None,
        gpu: None,
        surface: None,
        surface_config: None,
        renderer: None,
    };
    let _ = event_loop.run_app(&mut runner);
}
