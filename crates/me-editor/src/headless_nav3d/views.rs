use super::{Editor, Result, require};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_render::{CanvasDraw, EditorOverlayRenderer, FrameDebugCaptureInput, FrameDebugOverlay, FrameDebugTarget, SceneRenderer};
use me_ui::{UiRect, UiTree};
use std::{path::Path, sync::Arc};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

pub(super) struct WindowCapture<'a> {
    gpu: Arc<GpuDevice>,
    compositor: crate::compositor::EditorCompositor,
    target: OffscreenCaptureTarget,
    output: &'a Path,
}

impl<'a> WindowCapture<'a> {
    pub(super) fn new(output: &'a Path) -> Result<Self> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        let [width, height] = super::narrow::WINDOW_SIZE;
        let target = OffscreenCaptureTarget::try_new(&gpu, width, height)?;
        let compositor = crate::compositor::EditorCompositor::new(gpu.clone(), target.format);
        Ok(Self { gpu, compositor, target, output })
    }

    pub(super) fn save(&mut self, editor: &mut Editor, tree: &UiTree, viewport: UiRect, file: &str) -> Result {
        let paint = self.compositor.collect_ui_paint(tree);
        let slot = paint.viewports.iter().find(|slot| slot.view_id == 0).ok_or("Scene missing from window paint")?;
        require(slot.rect == viewport, format!("Scene paint slot {:?} differs from UI layout {viewport:?}", slot.rect))?;
        let (scene, _, _) = self.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
        let (scene, width, height) = scene.ok_or("Scene missing from prepared window views")?;
        self.compositor.render_frame(&[(0, &scene, width, height)], crate::overlay_cfg(&editor.app, &editor.state), false,
            &paint, &self.target.view, super::narrow::WINDOW_SIZE);
        let pixels = self.target.readback_rgba8(&self.gpu)?;
        image::save_buffer(self.output.join(file), &pixels, self.target.width, self.target.height, image::ColorType::Rgba8)?;
        println!("{file} · 880×640 · Scene {viewport:?}");
        Ok(())
    }
}

pub(super) struct Capture {
    gpu: Arc<GpuDevice>,
    renderer: SceneRenderer,
    overlay: EditorOverlayRenderer,
}

impl Capture {
    pub(super) fn new() -> Result<Self> {
        let gpu = GpuDevice::new_headless(GpuDeviceConfig::default())?;
        Ok(Self { renderer: SceneRenderer::new(gpu.clone(), FORMAT), overlay: EditorOverlayRenderer::new(&gpu, FORMAT), gpu })
    }

    pub(super) fn verify(&mut self, editor: &mut Editor, output: &std::path::Path) -> Result {
        editor.state.show_gizmos = true;
        editor.state.scene_is_2d = false;
        editor.state.selected = None;
        editor.command("Win_Navigation")?;
        let mut palette_mismatches = Vec::new();
        for (size, p1, p6) in [([1280, 720], [640, 347], [493, 533]), ([1024, 768], [512, 370], [355, 569])] {
            let [w, h] = size;
            let scene = game_scene(editor, size)?;
            let cfg = crate::viewport_scene::overlay_cfg(&editor.app, &editor.state);
            require(cfg.navmesh_gizmo.is_some(), "Scene Navigation overlay unavailable")?;
            let scene_overlay = view_overlay(0, &scene, size, cfg.clone(), false);
            let game_overlay = view_overlay(2, &scene, size, cfg.clone(), true);
            require(game_overlay.as_ref().is_some_and(|overlay| overlay.desc.navmesh_gizmo.is_none() && overlay.desc.nav_agent_gizmo.is_none()), "Game with Gizmos received a navigation descriptor")?;
            require(view_overlay(1, &scene, size, cfg.clone(), true).is_none() && view_overlay(3, &scene, size, cfg, true).is_none(), "Preview or auxiliary view received an editor overlay")?;
            let scene_pixels = self.frame(&scene, size, FrameDebugTarget::SceneView, scene_overlay)?;
            let game_pixels = self.frame(&scene, size, FrameDebugTarget::GameView, game_overlay)?;
            let reference = self.frame(&scene, size, FrameDebugTarget::GameView, None)?;
            let mae = game_pixels.iter().zip(&reference).map(|(&a, &b)| f64::from(a.abs_diff(b))).sum::<f64>() / (255.0 * reference.len() as f64);
            let wall = sample(&scene_pixels, w, p1);
            let blue = sample(&scene_pixels, w, p6);
            let ground = sample(&game_pixels, w, p6);
            let baseline = sample(&reference, w, p6);
            println!("NVU-05 {w}x{h} · P1 {wall:?} · P6 Scene {blue:?} Game {ground:?} Reference {baseline:?} · MAE {mae:.6}");
            image::save_buffer(output.join(format!("scene_{w}x{h}_f0.png")), &scene_pixels, w, h, image::ColorType::Rgba8)?;
            image::save_buffer(output.join(format!("game_{w}x{h}_f0.png")), &game_pixels, w, h, image::ColorType::Rgba8)?;
            image::save_buffer(output.join(format!("game_reference_{w}x{h}_f0.png")), &reference, w, h, image::ColorType::Rgba8)?;
            require(wall[0] - wall[2] >= 80 && wall[0] - wall[1] >= 70, "P1 wall color changed in Scene")?;
            require(blue[2] >= blue[0] + 35 && blue[2] >= 95, "P6 blue overlay missing in Scene")?;
            require(ground == baseline && mae <= 0.002, "P6 or image MAE indicates Game overlay bleed")?;
            if (baseline[2] - baseline[0]).abs() > 12 {
                palette_mismatches.push(format!("{w}x{h} P6 reference ground {baseline:?} exceeds the gray tolerance"));
            }
        }
        require(palette_mismatches.is_empty(), palette_mismatches.join(" | "))
    }

    pub(super) fn game_sample(&mut self, editor: &mut Editor, output: &std::path::Path, frame: u64) -> Result {
        let mut failures = Vec::new();
        for (size, probes) in [
            ([1280, 720], [[444, 369], [628, 194], [773, 304], [833, 366]]),
            ([1024, 768], [[303, 394], [499, 207], [654, 325], [718, 390]]),
        ] {
            let [w, h] = size;
            let scene = game_scene(editor, size)?;
            let pixels = self.frame(&scene, size, FrameDebugTarget::GameView, None)?;
            image::save_buffer(output.join(format!("play_{w}x{h}_f{frame}.png")), &pixels, w, h, image::ColorType::Rgba8)?;
            if let Some(index) = [0, 90, 150, 190].iter().position(|f| *f == frame) {
                let [r, g, b] = sample(&pixels, w, probes[index]);
                if g < r + 55 || g < b + 45 { failures.push(format!("Game {w}x{h} F{frame} agent probe expected green, got [{r}, {g}, {b}]")); }
            }
        }
        require(failures.is_empty(), failures.join(" | "))
    }

    fn frame(&mut self, scene: &me_render::ExtractedScene, size: [u32; 2], target: FrameDebugTarget, overlay: Option<FrameDebugOverlay>) -> Result<Vec<u8>> {
        let overlay_renderer = overlay.as_ref().map(|_| &self.overlay);
        let mut frame = self.renderer.capture_frame_debug(FrameDebugCaptureInput { target, scene, size, format: FORMAT, canvas: CanvasDraw::default(), overlay }, overlay_renderer)?;
        let step = frame.last_step();
        Ok(self.renderer.replay_frame_debug(&mut frame, overlay_renderer, step, Default::default())?.read_rgba8(&self.gpu)?)
    }
}

fn game_scene(editor: &mut Editor, [w, h]: [u32; 2]) -> Result<me_render::ExtractedScene> {
    let rect = me_ui::UiRect { x: 0.0, y: 0.0, width: w as f32, height: h as f32 };
    crate::game_input::sync_game_view(&mut editor.app, &editor.state, rect).0.map(|(scene, _, _)| scene).ok_or_else(|| "Game viewport unavailable".into())
}

fn view_overlay(id: u32, scene: &me_render::ExtractedScene, size: [u32; 2], overlay: crate::compositor::ViewportOverlayConfig, game_gizmos: bool) -> Option<FrameDebugOverlay> {
    crate::compositor::viewport_overlay(id, scene, size, 8192, overlay, game_gizmos, None, None)
        .map(|(desc, projection, depth)| FrameDebugOverlay { desc, projection, depth })
}

fn sample(image: &[u8], width: u32, [x, y]: [u32; 2]) -> [i32; 3] {
    let mut sums = [0; 3];
    for y in y - 1..=y + 1 {
        for x in x - 1..=x + 1 {
            let start = ((y * width + x) * 4) as usize;
            for (sum, value) in sums.iter_mut().zip(&image[start..start + 3]) { *sum += i32::from(*value); }
        }
    }
    sums.map(|sum| (sum + 4) / 9)
}
