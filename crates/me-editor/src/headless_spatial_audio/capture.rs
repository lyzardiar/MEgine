use super::*;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{PaintOutput, UiStyle, UiTree, WidgetKind};
use std::sync::Arc;

pub(super) fn run(output: &Path, setup: &str) -> Result {
    let (size, inspector, selected, view) = match setup {
        "wide" => ([1440, 900], 380.0, 100, "scene_view"),
        "narrow" => ([880, 640], 200.0, 100, "scene_view"),
        "conflict" => ([880, 640], 200.0, 20, "scene_view"),
        "scene" => ([1440, 900], 380.0, 100, "scene_view"),
        "game" => ([1440, 900], 380.0, 100, "game_view"),
        _ => return Err("--spatial-view expects wide, narrow, conflict, scene or game".into()),
    };
    require(output.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")), "spatial capture output must be PNG")?;
    let stage = me_project::StagingDir::new(output.parent().ok_or("missing capture parent")?).map_err(err)?;
    let mut editor = Editor::new(stage.path())?;
    ui::dock(&mut editor.state, size[0], inspector, view);
    editor.pose();
    editor.select(selected)?;
    if setup == "conflict" { editor.set_cameras(true, true)?; }
    if matches!(setup, "scene" | "game") {
        editor.state.scene_is_2d = false;
        editor.state.cam_yaw = 0.48;
        editor.state.cam_pitch = -0.36;
    }
    let focus = if setup == "conflict" { "AudioLstRemoveSelfBtn" } else { "AudioSpatialToggle" };
    editor.reveal(size, focus)?;

    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(err)?;
    let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
    let mut compositor = crate::compositor::EditorCompositor::new(Arc::clone(&gpu), target.format);
    editor.app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: gpu.device.limits().max_texture_dimension_2d, dpi_scale: 1.0 });
    editor.state.gpu_label = crate::gpu_label(&gpu);
    let (tree, paint) = editor.state.build_live_viewport_tree(&mut editor.app, size, |tree| compositor.collect_ui_paint(tree));
    let glyphs = match setup {
        "conflict" => {
            let mut glyphs = 0;
            for prefix in ["AudioListenerStatus::Badge::", "AudioLstSelectWinnerBtn::", "AudioLstMakeOnlyActiveBtn::", "AudioLstDisableSelfBtn::", "AudioLstRemoveSelfBtn::"] {
                glyphs += verify_glyphs(&mut compositor, &tree, &paint, prefix, false)?;
            }
            glyphs
        }
        "narrow" => {
            ui::visual::check_capsule(&tree)?;
            verify_glyphs(&mut compositor, &tree, &paint, "AudioLoopToggle::lbl", false)?
                + verify_glyphs(&mut compositor, &tree, &paint, "SceneAudioLinkLine::readout", true)?
        }
        _ => 0,
    };
    let (scene, preview, game) = compositor.prepare_viewports(&mut editor.app, &mut editor.state, &paint);
    let selected_view = if view == "game_view" { &game } else { &scene };
    require(selected_view.is_some(), format!("missing {view} offscreen slot"))?;
    let slots = [scene.as_ref(), preview.as_ref(), game.as_ref()];
    let views: Vec<_> = slots.into_iter().enumerate().filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
    let overlay = crate::overlay_cfg(&editor.app, &editor.state);
    let lod = compositor.plan_lod_views(&views, &mut editor.state);
    compositor.render_frame_with_view_plans(&views, overlay, &mut editor.state, &paint, &target.view, size, &lod);
    let rgba = target.readback_rgba8(&gpu).map_err(err)?;
    image::RgbaImage::from_raw(size[0], size[1], rgba).ok_or("invalid offscreen image size")?.save(output).map_err(err)?;
    println!("Spatial audio Editor capture {setup}: {}x{}, {glyphs} verified glyphs -> {}", size[0], size[1], output.display());
    Ok(())
}

fn verify_glyphs(compositor: &mut crate::compositor::EditorCompositor, tree: &UiTree, paint: &PaintOutput, prefix: &str, overlay: bool) -> Result<usize> {
    let quads = if overlay { &paint.overlay_text_quads } else { &paint.text_quads };
    let mut count = 0;
    for (_, label) in tree.iter().filter(|(_, node)| matches!(node.kind, WidgetKind::Label { .. }) && node.name.starts_with(prefix)) {
        let r = label.computed_rect;
        let painted: Vec<_> = quads.iter().filter(|quad| quad.clip_rect == [r.x, r.y, r.width, r.height]).collect();
        let mut reference = UiTree::new();
        let root = reference.spawn("FullLabel", label.kind.clone(), UiStyle { width: Some(512.0), height: Some(r.height), absolute_pos: None, overlay: false, ellipsis: false, ..label.style });
        reference.set_root(root);
        reference.compute_layout(512.0, r.height);
        let full = compositor.collect_ui_paint(&reference);
        require(!painted.is_empty() && painted.iter().map(|quad| quad.uv_rect).eq(full.text_quads.iter().map(|quad| quad.uv_rect)),
            format!("{} has missing or substituted glyphs", label.name))?;
        require(painted.iter().all(|quad| {
            let [x, y, w, h] = quad.bounds;
            x >= r.x && y >= r.y && x + w <= r.x + r.width && y + h <= r.y + r.height
        }), format!("{} clips a painted glyph", label.name))?;
        count += painted.len();
    }
    require(count > 0, format!("capture has no glyphs for {prefix}"))?;
    Ok(count)
}
