//! Real renderer, metrics and caret witnesses on an isolated project.

use super::require;
use crate::{compositor::EditorCompositor, font_importer, font_watcher, state::{EditorState, FocusPanel}};
use me_app::App;
use me_ecs::{Entity, Mut, ParentEntity, World};
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget, UiTextRenderer, wgpu};
use me_scene::{CanvasScaleMode, CanvasScaler, ContentFitMode, ContentSizeFitter, RectTransform, RuntimeCanvasEntityBinding, UiCanvas, UiInputField, UiText};
use me_ui::{UiTree, rect_layout::CanvasViewport};
use me_ui_bridge::{CanvasFontAssets, CanvasPrimitive, CanvasRuntime, CanvasView};
use std::{fs, path::Path, sync::Arc, time::{Duration, Instant}};

const FONT: &str = "assets/ProjectSans.ttf";
const FONT_BYTES: &[u8] = include_bytes!("../../../me-ui/assets/fonts/engine-builtin-sans.ttf");
const SIZE: [u32; 2] = [320, 180];

fn text_rect(width: f32, height: f32, y: f32) -> RectTransform {
    RectTransform { anchored_position: [0.0, y], size_delta: [width, height], ..Default::default() }
}

pub(super) fn capture_project(root: &Path, output: &Path) -> Result<String, String> {
    let project = me_project::Project::open(root).map_err(error)?;
    let scene = project.scene(None, me_project::Role::Editor, true).map_err(error)?;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.root, project.assets);
    state.open_scene_document(&scene.absolute, &mut app)?;
    state.game_aspect = crate::state::GameAspect::Free;
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    app.tick_edit_only();

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(error)?;
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), OffscreenCaptureTarget::new(&gpu, 1, 1).format);
    app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    font_watcher::frame_start(&mut state, &mut app, &mut compositor, Instant::now());
    let epoch = app.world.get_resource::<CanvasFontAssets>().ok_or("project font publication missing before capture")?.epoch();
    for [width, height] in [[1280, 720], [1024, 768]] {
        let slot = me_ui::UiRect { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        state.sync_game_slot(&mut app, slot);
        let image = compositor.capture_game(&mut app, &mut state, slot).map_err(error)?;
        require(image.dimensions() == (width, height), format!("Game output size for {width}x{height}: {:?}", image.dimensions()))?;
        require(app.world.resource::<CanvasRuntime>().frame().font_epoch() == epoch, "Game capture used a different font publication")?;
        image.save(output.join(format!("game-{width}x{height}.png"))).map_err(error)?;
    }
    Ok(format!("project_game=font epoch {epoch}; 1280x720 and 1024x768; {}", scene.relative.display()))
}

pub(super) fn verify(output: &Path) -> Result<String, String> {
    let stage = me_project::StagingDir::new(output).map_err(error)?;
    let root = stage.path();
    fs::create_dir_all(root.join("assets")).map_err(error)?;
    let path = root.join(FONT);
    fs::write(&path, FONT_BYTES).map_err(error)?;
    let (meta, _) = me_asset::import_font(root, FONT, me_asset::FontImportSettings::default()).map_err(error)?;
    me_project::ProjectFontSettings { default_font: Some(me_base::FontAssetRef { guid: Some(meta.guid), path: FONT.into() }), ..Default::default() }
        .save(root).map_err(error)?;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(root.to_owned(), root.join("assets"));
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(error)?;
    let target = OffscreenCaptureTarget::new(&gpu, SIZE[0], SIZE[1]);
    let renderer = UiTextRenderer::new(&gpu, target.format, 256);
    let mut compositor = EditorCompositor::new(Arc::clone(&gpu), target.format);
    let canvas = app.world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let label = app.world.spawn((ParentEntity(canvas), text_rect(110.0, 25.0, 35.0), UiText { text: "AAAA".into(), font_size: 20.0, wrap: false, ..Default::default() },
        ContentSizeFitter { enabled: true, horizontal_fit: ContentFitMode::PreferredSize, vertical_fit: ContentFitMode::PreferredSize })).id();
    let owner = app.world.spawn((ParentEntity(canvas), text_rect(170.0, 36.0, -35.0), UiInputField { text: "AAAA".into(), ..Default::default() })).id();
    let text = app.world.spawn((ParentEntity(owner), text_rect(158.0, 32.0, 0.0), UiText { font_size: 20.0, ..Default::default() })).id();
    app.world.get_mut::<UiInputField>(owner).unwrap().text_entity = RuntimeCanvasEntityBinding::bind(text);
    app.tick_edit_only();
    let now = Instant::now();
    let shell_atlas = compositor.glyph_atlas.cache_stamp();
    font_watcher::frame_start(&mut state, &mut app, &mut compositor, now);
    let frame = |app: &mut App| {
        let viewport = CanvasViewport::from_target(SIZE[0], SIZE[1], 1.0);
        let mut scene = CanvasRuntime::default();
        scene.layout_frame(&mut app.world, CanvasView::new(0, viewport, None));
        app.world.resource_scope(|world, mut game: Mut<CanvasRuntime>| {
            let view = CanvasView::new(2, viewport, None);
            game.layout_frame(world, view);
            if !game.set_input_focus(world, Some(owner)) { return Err("real input could not focus".into()); }
            game.layout_frame(world, view);
            let caret = game.ime_cursor_area(world).ok_or("real input caret missing")?.x;
            let width = game.frame().node(label).ok_or("Game fitted label missing")?.target_rect.width;
            let scene_width = scene.frame().node(label).ok_or("Scene fitted label missing")?.target_rect.width;
            let epoch = game.frame().font_epoch();
            require(epoch == scene.frame().font_epoch() && (width - scene_width).abs() < 0.01, "Scene and Game consumed different font publications")?;
            Ok::<_, String>((scene, epoch, width, caret))
        })
    };
    let (before, epoch, width, caret) = frame(&mut app)?;
    let first = pixels(&before, &app.world, label, &gpu, &mut compositor, &renderer, &target)?;
    let game = app.world.resource::<CanvasRuntime>();
    require(pixels(game, &app.world, label, &gpu, &mut compositor, &renderer, &target)? == first, "Scene and Game text pixels differ before publication")?;
    require(first.chunks_exact(4).any(|pixel| pixel[0] > 96), "font pixel probe did not render glyphs")?;

    fs::write(&path, &FONT_BYTES[..12]).map_err(error)?;
    font_watcher::frame_start(&mut state, &mut app, &mut compositor, now + Duration::from_millis(50));
    let (pending, pending_epoch, pending_width, pending_caret) = frame(&mut app)?;
    require((pending_epoch, pending_width, pending_caret) == (epoch, width, caret), "half-write changed layout or caret")?;
    require(pixels(&pending, &app.world, label, &gpu, &mut compositor, &renderer, &target)? == first, "half-write changed pixels")?;

    let wider = widen_advances(FONT_BYTES)?;
    fs::write(&path, &wider).map_err(error)?;
    font_watcher::frame_start(&mut state, &mut app, &mut compositor, now + Duration::from_millis(100));
    let (after, next_epoch, next_width, next_caret) = frame(&mut app)?;
    require(next_epoch == epoch + 1 && next_width > width + 8.0 && next_caret > caret + 8.0,
        format!("publishing frame did not widen fit and input: epoch {epoch}→{next_epoch}, width {width}→{next_width}, caret {caret}→{next_caret}"))?;
    let updated = pixels(&after, &app.world, label, &gpu, &mut compositor, &renderer, &target)?;
    let game = app.world.resource::<CanvasRuntime>();
    require(pixels(game, &app.world, label, &gpu, &mut compositor, &renderer, &target)? == updated, "Scene and Game text pixels differ after publication")?;
    let changed = first.chunks_exact(4).zip(updated.chunks_exact(4)).filter(|(a, b)| a != b).count();
    require(changed > 40, "publishing frame did not change glyph pixels")?;
    require(compositor.glyph_atlas.cache_stamp() == shell_atlas, "Canvas reload reset the Editor shell atlas")?;

    fs::write(&path, &wider).map_err(error)?;
    font_watcher::frame_start(&mut state, &mut app, &mut compositor, now + Duration::from_millis(150));
    require(app.world.resource::<CanvasFontAssets>().epoch() == next_epoch && !state.scene_dirty, "repeat published a second epoch or dirtied the scene")?;

    state.selected_asset = Some(path.clone());
    state.focus_panel = FocusPanel::Project;
    font_importer::sync(&mut state, &app);
    let mut tree = UiTree::new();
    let inspector = font_importer::build(&mut tree, &app, &state, &path, 200.0, 640.0);
    tree.set_root(inspector);
    tree.compute_layout(200.0, 640.0);
    compositor.prepare_font_specimen(&mut state, &tree);
    let specimen = state.font_import.rendered_metrics.as_ref().ok_or("isolated font specimen did not shape")?;
    require(specimen.covered > 0 && specimen.missing.contains(&'按'), "specimen leaked host fallback or lost glyph coverage")?;
    require(app.world.resource::<CanvasFontAssets>().epoch() == next_epoch, "specimen changed the published Canvas epoch")?;
    Ok(format!("live_scene_game=epoch {epoch}→{next_epoch}; Scene/Game RGBA identical at both epochs; pending RGBA identical; fit {width:.2}→{next_width:.2}px; caret {caret:.2}→{next_caret:.2}px; {changed} pixels changed; isolated specimen=covered {}, missing {}",
        specimen.covered, specimen.missing.len()))
}

fn error(error: impl std::fmt::Display) -> String { error.to_string() }

fn widen_advances(font: &[u8]) -> Result<Vec<u8>, String> {
    let mut bytes = font.to_vec();
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    let rows = &font[12..12 + count * 16];
    let table = |tag: &[u8; 4]| -> Result<usize, String> {
        let row = rows.chunks_exact(16).find(|row| &row[..4] == tag).ok_or("fixture table absent")?;
        Ok(u32::from_be_bytes(row[8..12].try_into().unwrap()) as usize)
    };
    let hhea = table(b"hhea")?;
    let hmtx = table(b"hmtx")?;
    let advances = u16::from_be_bytes([font[hhea + 34], font[hhea + 35]]) as usize;
    for i in 0..advances {
        let start = hmtx + i * 4;
        let width = u16::from_be_bytes([font[start], font[start + 1]]);
        bytes[start..start + 2].copy_from_slice(&width.saturating_add(320).to_be_bytes());
    }
    bytes.push(0);
    Ok(bytes)
}

fn pixels(runtime: &CanvasRuntime, world: &World, entity: Entity, gpu: &GpuDevice, compositor: &mut EditorCompositor, renderer: &UiTextRenderer, target: &OffscreenCaptureTarget) -> Result<Vec<u8>, String> {
    let frame = runtime.frame();
    let command = runtime.draw_commands(world, |_, _, _| None).into_iter().find(|command| command.entity == entity && matches!(command.primitive, CanvasPrimitive::Text { .. }))
        .ok_or("rendered Canvas text command missing")?;
    let mut quads = Vec::new();
    frame.prepare_font_atlas(gpu, &mut compositor.canvas_atlas);
    frame.emit_command_text(gpu, &mut compositor.canvas_atlas, &command, &mut quads);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &target.view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
            ..Default::default()
        });
    }
    renderer.render(gpu, &mut encoder, &target.view, SIZE, &compositor.canvas_atlas, &quads);
    gpu.queue.submit(Some(encoder.finish()));
    target.readback_rgba8(gpu).map_err(error)
}
