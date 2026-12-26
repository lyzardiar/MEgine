//! Offscreen end-to-end acceptance using the ordinary Editor input and compositor.

mod fixtures;
mod camera_stack_probe;
mod virtual_camera_2d;
pub(crate) use camera_stack_probe::capture_trail_legacy;
mod camera_stack_inspector;
mod graph_checks;
#[path = "headless_canvas_image_mask.rs"]
mod image_mask;
mod pixel_history;
mod stencil_checks;
mod sprite_mask_authoring;
mod sprite_mask_evidence;
mod static_mesh_lod;
mod workspace_checks;

use crate::compositor::EditorCompositor;
use crate::controls::{EditorInputController, hover_name};
use crate::tool_state::frame_debugger_actions::{Attachment, Status};
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, wgpu};
use me_project::StagingDir;
use me_render::ExtractedScene;
use me_ui::{DockNode, DockTab, SplitAxis, UiRect, UiTree};
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
#[path = "headless_render_texture/runtime.rs"]
pub(crate) mod render_texture_runtime;
const CANVAS: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";
const PBR: &str = "assets/pbr-showcase/scenes/Main.mscene";
const FULL: [u32; 2] = [1600, 900];

pub(crate) fn run_if_requested(args: &[String]) -> Option<Result> {
    if let Some(result) = render_texture_runtime::run_if_requested(args) { return Some(result); }
    if let Some(result) = static_mesh_lod::run_if_requested(args) { return Some(result); }
    if let Some(result) = camera_stack_inspector::run_if_requested(args) { return Some(result); }
    if let Some(result) = virtual_camera_2d::run_if_requested(args) { return Some(result); }
    if let Some(result) = camera_stack_probe::run_if_requested(args) { return Some(result); }
    if let Some(result) = image_mask::run_if_requested(args) { return Some(result); }
    if let Some(result) = sprite_mask_authoring::run_if_requested(args) { return Some(result); }
    if let Some(result) = sprite_mask_evidence::run_if_requested(args) { return Some(result); }
    let index = args.iter().position(|arg| matches!(arg.as_str(), "--verify-frame-debugger" | "--verify-frame-debugger-stencil" | "--verify-frame-debugger-pixel-history"))?;
    Some((|| {
        let flag = &args[index];
        require(args.iter().any(|arg| arg == "--nographics"), format!("{flag} requires --nographics"))?;
        let dir = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or_else(|| format!("expected {flag} <output directory>"))?;
        let no_timestamps = args.iter().any(|arg| arg == "--no-gpu-timestamps");
        if flag == "--verify-frame-debugger-stencil" { return stencil_checks::run(Path::new(dir), no_timestamps); }
        let pixel_only = flag == "--verify-frame-debugger-pixel-history";
        let output = PathBuf::from(dir);
        std::thread::Builder::new().name("frame-debugger-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let result = if pixel_only { pixel_history::verify_only(&output, no_timestamps) } else { verify(&output, no_timestamps) };
                result.map_err(|error| error.to_string())
            })?.join().map_err(|_| "Frame Debugger verification thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path, no_timestamps: bool) -> Result {
    let output = std::path::absolute(output)?;
    let pixel_history = with_fixture_editor(&output, no_timestamps, &[CANVAS, PBR], |editor| {
        println!("adapter={} backend={:?} timestamps={}", editor.gpu.caps.adapter_name,
            editor.gpu.caps.backend, editor.gpu.caps.supports_timestamp_query);
        let canvas_order = fixtures::canvas(editor, &output)?;
        graph_checks::canvas(editor)?;
        let pbr_order = fixtures::pbr(editor, &output)?;
        write_ron(&output.join("event_order.ron"), &(canvas_order, pbr_order))?;
        workspace_checks::verify(editor, &output.join("ui"))?;
        graph_checks::verify(editor, &output)?;
        pixel_history::verify(editor, &output.join("pixel-history"))
    })?;
    println!("{pixel_history}");
    println!("Frame Debugger offscreen verification passed");
    Ok(())
}

fn with_fixture_editor<T>(output: &Path, no_timestamps: bool, fixtures: &[&str], verify: impl FnOnce(&mut Editor) -> Result<T>) -> Result<T> {
    fs::create_dir_all(output)?;
    let project = StagingDir::new(output)?;
    let path = project.path().to_path_buf();
    let result = fixture_editor(&path, no_timestamps, fixtures).and_then(|mut editor| verify(&mut editor));
    drop(project);
    let cleanup_error = match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return result,
        Err(error) => format!("could not confirm removal of Frame Debugger fixture project {}: {error}", path.display()),
        Ok(_) => format!("Frame Debugger fixture project remains after cleanup: {}", path.display()),
    };
    match result {
        Ok(_) => Err(cleanup_error.into()),
        Err(error) => Err(format!("{error}. {cleanup_error}").into()),
    }
}

fn fixture_editor(project: &Path, no_timestamps: bool, fixtures: &[&str]) -> Result<Editor> {
    let root = std::env::current_dir()?;
    for fixture in fixtures {
        require(root.join(fixture).is_file(), format!("fixture missing: {fixture}; run from the repository root"))?;
        let pack = Path::new(fixture).parent().and_then(Path::parent).ok_or("invalid fixture pack path")?;
        crate::headless_canvas::copy_fixture(&root.join(pack), &project.join(pack))?;
    }
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { disable_timestamp_query: no_timestamps, enable_validation: true, ..Default::default() })?;
    Ok(Editor::new(gpu, project.to_path_buf()))
}

fn require(ok: bool, detail: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(detail.into().into()) }
}

fn write_ron(path: &Path, value: &impl serde::Serialize) -> Result {
    fs::write(path, ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())?)?;
    Ok(())
}

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    compositor: EditorCompositor,
    gpu: Arc<GpuDevice>,
    target: OffscreenCaptureTarget,
    presented_frames: u64,
}

impl Editor {
    fn new(gpu: Arc<GpuDevice>, project: PathBuf) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, FULL[0], FULL[1]);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        let state = EditorState::for_project(project.clone(), project.join("assets"));
        let mut app = crate::build_editor_app(true);
        app.insert_resource(crate::game_input::GameViewportMetrics {
            texture_limit: gpu.device.limits().max_texture_dimension_2d,
            dpi_scale: 1.0,
        });
        Self { state, app, gpu, target, compositor, controls: EditorInputController::default(), presented_frames: 0 }
    }

    fn load(&mut self, scene: &str) -> Result {
        let path = self.state.project_root.join(scene);
        self.state.try_load_mscene_path_into_viewport(&path, &mut self.app, Some(&mut self.compositor.scene_renderer))?;
        self.app.tick_edit_only();
        Ok(())
    }

    fn set_workspace(&mut self, size: [u32; 2], panel_width: Option<f32>) {
        if [self.target.width, self.target.height] != size {
            self.target = OffscreenCaptureTarget::new(&self.gpu, size[0], size[1]);
        }
        let tabs = |id: &str, title: &str| DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 };
        let split = |axis, ratio, first, second| DockNode::Split { axis, ratio, first: Box::new(first), second: Box::new(second) };
        let panel = tabs("frame_debugger", "Frame Debugger");
        let scene = tabs("scene_view", "Scene");
        let game = tabs("game_view", "Game");
        self.state.dock.main = if let Some(width) = panel_width {
            split(SplitAxis::Horizontal, width / size[0] as f32, panel, split(SplitAxis::Vertical, 0.5, scene, game))
        } else {
            split(SplitAxis::Vertical, 0.48, split(SplitAxis::Horizontal, 0.35, scene, game), panel)
        };
        self.state.dock.maximized = None;
    }

    fn tree(&mut self) -> UiTree {
        let (width, height) = (self.target.width as f32, self.target.height as f32);
        let theme = crate::theme_ext::build_ide_theme();
        crate::workspace::layout_inspector_focus(&mut self.app, &mut self.state, |app, state| {
            crate::workspace::build_editor_ui_tree(&theme, app, state, width, height)
        })
    }

    fn click(&mut self, id: &str) -> Result {
        self.click_child(id, id)
    }

    fn click_child(&mut self, child: &str, owner: &str) -> Result {
        let tree = self.tree();
        let rect = crate::workspace::find_rect(&tree, child).ok_or_else(|| format!("missing widget {child}"))?;
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        let hit = hover_name(&tree, x, y);
        require(rect.width > 0.0 && rect.height > 0.0 && hit == owner,
            format!("{child} expected hit {owner}, got {hit:?} at ({x:.1}, {y:.1})"))?;
        self.click_at([x, y]);
        Ok(())
    }

    fn click_at(&mut self, [x, y]: [f32; 2]) {
        for edge in [ElementState::Pressed, ElementState::Released] {
            let tree = self.tree();
            self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
            let tree = self.tree();
            self.controls.handle_mouse_button(MouseButton::Left, edge, &tree, &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
            self.state.flush_game_input(&mut self.app);
            self.app.tick_edit_only();
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        for pressed in [true, false] {
            self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                &mut self.state, &mut self.app, Some(&mut self.compositor.scene_renderer));
        }
        self.controls.modifiers = ModifiersState::empty();
    }

    fn frame(&mut self) -> Result { self.frame_with_tree().map(|_| ()) }

    fn frame_with_tree(&mut self) -> Result<UiTree> {
        let mut tree = self.tree();
        let mut paint = self.compositor.collect_ui_paint(&tree);
        let (scene, preview, game) = self.compositor.prepare_viewports(&mut self.app, &mut self.state, &paint);
        let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        let lod = self.compositor.plan_lod_views(&views, &mut self.state);
        let size = [self.target.width, self.target.height];
        if let Some(updated) = self.compositor.refresh_lod_inspector(&mut self.state, &lod, |state| {
            crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, state, size[0] as f32, size[1] as f32)
        }) { (tree, paint) = updated; }
        self.draw_prepared_frame(&paint, &views, &lod)?;
        Ok(tree)
    }

    fn draw_frame(&mut self, paint: &me_ui::paint::PaintOutput, slots: [&crate::ViewportSceneSlot; 3]) -> Result {
        let views: Vec<_> = slots.into_iter().map(Option::as_ref).enumerate()
            .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
        let lod = self.compositor.plan_lod_views(&views, &mut self.state);
        self.draw_prepared_frame(paint, &views, &lod)
    }

    fn draw_prepared_frame(&mut self, paint: &me_ui::paint::PaintOutput, views: &[(u32, &ExtractedScene, u32, u32)], lod: &crate::lod_viewport::LodViewportPlans) -> Result {
        let overlay = crate::overlay_cfg(&self.app, &self.state);
        let stats = self.compositor.render_frame_with_view_plans(views, overlay, &mut self.state, paint,
            &self.target.view, [self.target.width, self.target.height], lod);
        self.presented_frames += 1;
        self.app.world.insert_resource(self.compositor.game_frame_stats(stats));
        if let Some(error) = &self.state.tools.frame_dbg.error { return Err(error.clone().into()); }
        Ok(())
    }

    fn frozen(&mut self) -> Result {
        for _ in 0..3 {
            self.frame()?;
            let fd = &self.state.tools.frame_dbg;
            if fd.status == Status::Frozen && fd.preview.is_some() && !fd.preview_dirty { return Ok(()); }
        }
        Err("target viewport did not produce a frozen preview in three Editor frames".into())
    }

    fn slot(&mut self, name: &str) -> Result<UiRect> {
        crate::workspace::find_rect(&self.tree(), name).ok_or_else(|| format!("missing viewport {name}").into())
    }

    fn live_game(&mut self) -> Result<image::RgbaImage> {
        let slot = self.slot("game_view")?;
        self.compositor.capture_game(&mut self.app, &mut self.state, slot)
    }

    fn screenshot(&mut self, path: &Path) -> Result<image::RgbaImage> {
        self.frame()?;
        self.save_screenshot(path)
    }

    fn save_screenshot(&self, path: &Path) -> Result<image::RgbaImage> {
        let pixels = self.target.readback_rgba8(&self.gpu)?;
        let image = rgba([self.target.width, self.target.height], pixels)?;
        image.save(path)?;
        Ok(image)
    }

    fn replay(&mut self, step: usize, attachment: Attachment, path: &Path) -> Result<image::RgbaImage> {
        self.state.tools.frame_dbg.set_step(step);
        self.frame()?;
        let fd = &self.state.tools.frame_dbg;
        require(fd.selected == step && fd.options.attachment == attachment && !fd.preview_dirty,
            format!("step {step} did not replay with the expected attachment"))?;
        let preview = fd.preview.as_ref().ok_or("missing session preview texture")?;
        let image = read_preview(&self.gpu, preview)?;
        image.save(path)?;
        Ok(image)
    }
}

fn rgba([w, h]: [u32; 2], data: Vec<u8>) -> Result<image::RgbaImage> {
    image::RgbaImage::from_raw(w, h, data).ok_or_else(|| "invalid GPU readback size".into())
}

pub(super) fn read_preview(gpu: &GpuDevice, preview: &wgpu::TextureView) -> Result<image::RgbaImage> {
    let texture = preview.texture();
    let [w, h] = [texture.width(), texture.height()];
    require(texture.format() == wgpu::TextureFormat::Rgba8UnormSrgb
        && texture.usage().contains(wgpu::TextureUsages::COPY_SRC), "normalized preview must support exact sRGB RGBA8 readback")?;
    let pitch = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("editor-frame-debugger-preview-readback"),
        size: u64::from(pitch) * u64::from(h),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("editor-frame-debugger-readback") });
    encoder.copy_texture_to_buffer(texture.as_image_copy(), wgpu::TexelCopyBufferInfo {
        buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(pitch), rows_per_image: Some(h) },
    }, texture.size());
    gpu.queue.submit(Some(encoder.finish()));
    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| { let _ = tx.send(result); });
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let mapped = slice.get_mapped_range()?;
    let pixels = mapped.chunks_exact(pitch as usize).flat_map(|row| row[..(w * 4) as usize].iter().copied()).collect();
    drop(mapped);
    buffer.unmap();
    rgba([w, h], pixels)
}

fn pixel_delta(before: &image::RgbaImage, after: &image::RgbaImage) -> Result<(usize, u8)> {
    require(before.dimensions() == after.dimensions(), format!("image dimensions differ: {:?} vs {:?}", before.dimensions(), after.dimensions()))?;
    let mut changed = 0;
    let mut max = 0;
    for (a, b) in before.pixels().zip(after.pixels()) {
        let delta = a.0.into_iter().zip(b.0).map(|(x, y)| x.abs_diff(y)).max().unwrap_or(0);
        changed += usize::from(delta != 0);
        max = max.max(delta);
    }
    Ok((changed, max))
}
