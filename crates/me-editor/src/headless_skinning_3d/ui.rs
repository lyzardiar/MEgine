use super::{Replay, Report, Result};
use crate::{controls_ctx::find_named_rect, state::FocusPanel, tool_state::AnimatorSelection};
use me_anim::AnimatorController;
use me_gpu::OffscreenCaptureTarget;
use me_ui::{DockNode, DockTab, SplitAxis, UiTree, WidgetKind};
use serde_json::json;
use std::path::Path;

const WIDE: [u32; 2] = [1600, 900];

fn tabs(id: &str) -> Box<DockNode> { Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, id, true)], active: 0 }) }

fn split(axis: SplitAxis, ratio: f32, first: Box<DockNode>, second: Box<DockNode>) -> Box<DockNode> {
    Box::new(DockNode::Split { axis, ratio, first, second })
}

fn layout(editor: &mut Replay, size: [u32; 2], inspector: f32, pane: &str, tray: &str) {
    let width = size[0] as f32 - crate::workspace::SPLIT;
    let panel = split(SplitAxis::Vertical, 0.65, tabs(pane), tabs(tray));
    let remainder = width - 130.0 - crate::workspace::SPLIT;
    let center = split(SplitAxis::Horizontal, (remainder - inspector) / remainder, panel, tabs("inspector"));
    editor.state.dock.main = *split(SplitAxis::Horizontal, 130.0 / width, tabs("hierarchy"), center);
    editor.state.dock.maximized = None;
    editor.state.show_activity_bar = false;
}

fn tree(editor: &mut Replay, [w, h]: [u32; 2]) -> UiTree {
    crate::mesh_inspector::sync_mesh_inspector(&mut editor.state, &mut editor.compositor.scene_renderer);
    crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, w as f32, h as f32)
}

struct UiCapture {
    rgba: Vec<u8>,
    preview_clear: Option<[u8; 4]>,
}

fn capture(editor: &mut Replay, tree: &UiTree, size: [u32; 2], output: &Path, name: &str, report: &mut Report) -> Result<UiCapture> {
    let target = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let paint = editor.compositor.collect_ui_paint(tree);
    let (scene, preview, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let preview_clear = preview.as_ref().map(|(scene, _, _)| scene.camera.clear_color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
    let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
        .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
    editor.compositor.render_frame(&views, crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, size);
    let path = output.join(name);
    let rgba = target.readback_rgba8(&editor.gpu)?;
    image::save_buffer(&path, &rgba, size[0], size[1], image::ColorType::Rgba8)?;
    report.evidence.insert(name.into(), json!({"path": path, "nodes": tree.iter().count(), "viewports": views.iter().map(|(id, _, w, h)| [*id, *w, *h]).collect::<Vec<_>>()}));
    Ok(UiCapture { rgba, preview_clear })
}

fn check_preview_frame(report: &mut Report, id: &str, tree: &UiTree, size: [u32; 2], frame: &UiCapture) -> Result {
    let rect = find_named_rect(tree, "MaterialPreviewViewport").ok_or("missing preview")?;
    let clear = frame.preview_clear.ok_or("missing preview scene")?;
    let [x, y, w, h] = [rect.x, rect.y, rect.width, rect.height].map(|v| v.round() as u32);
    if x + w > size[0] || y + h > size[1] { return Err("preview exceeds capture bounds".into()); }
    let mut bounds = [w, h, 0, 0];
    let mut pixels = 0;
    for row in 0..h {
        for col in 0..w {
            let start = (((y + row) * size[0] + x + col) * 4) as usize;
            if frame.rgba[start..start + 4] == clear { continue; }
            bounds = [bounds[0].min(col), bounds[1].min(row), bounds[2].max(col), bounds[3].max(row)];
            pixels += 1;
        }
    }
    report.check(id, pixels > 500 && bounds[0] >= 2 && bounds[1] >= 2 && bounds[2] + 2 < w && bounds[3] + 2 < h,
        json!({"viewport": [x, y, w, h], "clear_rgba": clear, "foreground_bounds": bounds, "pixels": pixels}));
    Ok(())
}

fn visible(tree: &UiTree, id: &str) -> bool { find_named_rect(tree, id).is_some_and(|rect| rect.width >= 20.0 && rect.height > 0.0) }

fn title(tree: &UiTree, id: u32) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::ViewportSlot { view_id, .. } if *view_id == id) && node.computed_rect.width > 0.0)
}

fn label(tree: &UiTree, text: &str) -> bool {
    tree.iter().any(|(_, node)| matches!(&node.kind, WidgetKind::Label { text: value, .. } if value.contains(text)))
}

fn consecutive_labels(tree: &UiTree, prefix: &str) -> String {
    let mut labels = tree.iter().filter_map(|(_, node)| {
        let index = node.name.strip_prefix(prefix)?.parse::<usize>().ok()?;
        match &node.kind { WidgetKind::Label { text, .. } => Some((index, text.as_str())), _ => None }
    }).collect::<Vec<_>>();
    labels.sort_unstable_by_key(|(index, _)| *index);
    labels.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(" ")
}

pub(super) fn importer(editor: &mut Replay, model: &Path, output: &Path, report: &mut Report) -> Result {
    editor.state.open_folder(model.parent().ok_or("missing model directory")?.to_owned());
    editor.state.selected_asset = Some(model.to_owned());
    editor.state.focus_panel = FocusPanel::Project;
    editor.state.show_material_preview = true;
    layout(editor, WIDE, 380.0, "scene_view", "project");
    let _ = tree(editor, WIDE);
    let mut rig = false;
    for tab in 0..4 {
        let id = format!("GlbTab_{tab}");
        crate::inspector_skinned_3d::preview_command(&mut editor.state, &id);
        let current = tree(editor, WIDE);
        if tab == 1 { rig = label(&current, "Root") && label(&current, "Tip") && label(&current, "2 / 256 Joints"); }
    }
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "PreviewMode_Mat");
    let material = tree(editor, WIDE);
    let preview = crate::viewport_scene::build_preview_scene(&editor.app, &editor.state, 2.0);
    report.check("ui-importer-material", label(&material, "Sphere · glTF factors only") && label(&material, "Default glTF material")
        && visible(&material, "GlbPreviewMat_0") && visible(&material, "GlbSaveMat_0")
        && preview.draws.first().is_some_and(|draw| draw.mesh_id == 1 && draw.skin.is_none() && draw.base_color == [1.0; 4]),
        json!({"mesh": preview.draws.first().map(|draw| draw.mesh_id)}));
    let frame = capture(editor, &material, WIDE, output, "ui-06-glb-material-preview-1600x900.png", report)?;
    check_preview_frame(report, "ui-material-preview-frame", &material, WIDE, &frame)?;
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "PreviewMode_Mesh");
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "GlbTab_2");
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "GlbClipRow_1");
    crate::inspector_skinned_3d::preview_scrub(&mut editor.state, 0.5);
    let wide = tree(editor, WIDE);
    report.check("ui-importer-animation", rig && visible(&wide, "Slider_GlbPrevTime") && title(&wide, 1)
        && label(&wide, "Bend90") && label(&wide, "0.50s / 1.00s"), json!({"rig": rig, "preview": title(&wide, 1)}));
    let frame = capture(editor, &wide, WIDE, output, "ui-01-glb-importer-anim-preview-1600x900.png", report)?;
    check_preview_frame(report, "ui-importer-bent-frame", &wide, WIDE, &frame)?;

    let size = [880, 640];
    layout(editor, size, 200.0, "scene_view", "project");
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "GlbTab_0");
    let narrow = tree(editor, size);
    let rects = (0..4).filter_map(|index| find_named_rect(&narrow, &format!("GlbTab_{index}"))).collect::<Vec<_>>();
    let buttons = rects.iter().map(|rect| [rect.x, rect.y, rect.width, rect.height]).collect::<Vec<_>>();
    let inspector = find_named_rect(&narrow, "InspectorBody");
    report.check("ui-narrow-200px", rects.len() == 4 && rects.iter().all(|rect| rect.width >= 42.0 && rect.x + rect.width <= size[0] as f32)
        && rects.windows(2).all(|pair| pair[0].x + pair[0].width <= pair[1].x + 0.1)
        && ["Mdl", "Rig", "Anim", "Mat"].into_iter().all(|text| label(&narrow, text))
        && inspector.is_some_and(|rect| (rect.width - 200.0).abs() <= 1.0), json!({"tabs": buttons, "inspector_body_width": inspector.map(|rect| rect.width)}));
    capture(editor, &narrow, size, output, "ui-05-narrow-880x640-200px-inspector.png", report).map(drop)
}

fn check_scene_bounds(editor: &mut Replay, report: &mut Report) -> Result {
    use crate::state::HandlePivot;
    use me_base::Vec3;
    let (mode, target, distance) = (editor.state.handle_pivot, editor.state.cam_target, editor.state.cam_distance);
    editor.state.handle_pivot = HandlePivot::Pivot;
    let pivot = crate::overlay_cfg(&editor.app, &editor.state).gizmo_origin.ok_or("missing pivot")?;
    editor.state.handle_pivot = HandlePivot::Center;
    let overlay = crate::overlay_cfg(&editor.app, &editor.state);
    let center = overlay.gizmo_origin.ok_or("missing center")?;
    let model = overlay.selection_model.ok_or("missing selection model")?;
    let (min, max) = overlay.selection_aabb.ok_or("missing selection box")?;
    editor.state.focus_selected(&mut editor.app);
    let (focus, zoom) = (editor.state.cam_target, editor.state.cam_distance);
    (editor.state.handle_pivot, editor.state.cam_target, editor.state.cam_distance) = (mode, target, distance);
    let expected = Vec3::new(1.1, 0.6, 0.0);
    report.check("ui-f30-selection-bounds", Vec3::from_array(min).abs_diff_eq(Vec3::new(0.0, -0.2, -0.2), 1e-4)
        && Vec3::from_array(max).abs_diff_eq(Vec3::new(1.2, 1.0, 0.2), 1e-4)
        && model.transform_point3((Vec3::from_array(min) + Vec3::from_array(max)) * 0.5).abs_diff_eq(expected, 1e-4),
        json!({"min": min, "max": max, "model": model.to_cols_array()}));
    report.check("ui-f30-gizmo-focus", center.abs_diff_eq(expected, 1e-4) && pivot.abs_diff_eq(Vec3::new(0.5, 0.2, 0.0), 1e-4)
        && focus.abs_diff_eq(expected, 1e-4) && (zoom - Vec3::new(0.6, 0.6, 0.2).length() * 2.35).abs() < 1e-4,
        json!({"pivot": pivot.to_array(), "center": center.to_array(), "focus": focus.to_array(), "distance": zoom}));
    Ok(())
}

fn scene_picking(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    use crate::{controls::EditorInputController, state::OpenMenu};
    use me_base::Vec3;
    use winit::event::{ElementState, MouseButton};
    layout(editor, WIDE, 370.0, "scene_view", "project");
    let state = &mut editor.state;
    let saved = (state.cam_yaw, state.cam_pitch, state.cam_target, state.cam_distance, state.scene_is_iso, state.show_gizmos);
    (state.cam_yaw, state.cam_pitch, state.cam_target, state.cam_distance, state.scene_is_iso, state.show_gizmos) = (0.0, 0.0, Vec3::new(0.0, 0.55, 0.0), 3.1, true, false);
    let mut input = EditorInputController::default();
    let limit = editor.gpu.device.limits().max_texture_dimension_2d;
    let mut click = |x, y, button| -> Result<(Option<String>, [u32; 2])> {
        let scene = tree(editor, WIDE);
        let rect = find_named_rect(&scene, "scene_view").ok_or("missing Scene viewport")?;
        let size = crate::game_input::viewport_dimensions(&editor.app.world, [rect.width, rect.height]).map(|side| side.min(limit));
        let scene_view = crate::viewport_scene::build_mesh_pick_scene(&editor.app, &editor.state, rect.width / rect.height);
        let camera = scene_view.frame_camera(size, limit).ok_or("missing Scene frame camera")?;
        let ndc = camera.view_proj.project_point3(Vec3::new(x, y, 0.2));
        input.cursor_px = [rect.x + (ndc.x + 1.0) * rect.width * 0.5, rect.y + (1.0 - ndc.y) * rect.height * 0.5];
        for event in [ElementState::Pressed, ElementState::Released] {
            input.handle_mouse_button(button, event, &scene, &mut editor.state, &mut editor.app, Some(&mut editor.compositor.scene_renderer));
        }
        Ok((editor.state.selected.and_then(|e| editor.app.world.get::<me_scene::SceneName>(e)).map(|n| n.0.clone()), size))
    };
    let (vacant, _) = click(2.1, 0.2, MouseButton::Left)?;
    let (rest, _) = click(-0.9, 0.2, MouseButton::Left)?;
    let (corner, _) = click(0.75, 0.9, MouseButton::Left)?;
    let (bent, _) = click(1.5, 0.9, MouseButton::Left)?;
    report.check("ui-f30-scene-pick", vacant.is_none() && rest.as_deref() == Some("Arm_Rest") && corner.is_none() && bent.as_deref() == Some("Arm_Bent"),
        json!({"vacant": vacant, "rest": rest, "empty_corner": corner, "bent": bent}));
    let (selected, target_size) = click(1.5, 0.9, MouseButton::Right)?;
    let hit = editor.state.scene_ctx_hit.filter(|(e, _)| Some(*e) == editor.state.selected).map(|(_, p)| p);
    report.check("ui-f30-scene-menu", editor.state.open_menu == OpenMenu::SceneContext && selected.as_deref() == Some("Arm_Bent")
        && hit.is_some_and(|p| p.abs_diff_eq(Vec3::new(1.5, 0.9, 0.2), 1e-3)),
        json!({"selected": selected, "point": hit.map(|p| p.to_array()), "open_menu": format!("{:?}", editor.state.open_menu), "target_size": target_size}));
    editor.state.close_menus();
    editor.state.show_gizmos = true;
    let scene = tree(editor, WIDE);
    capture(editor, &scene, WIDE, output, "ui-07-scene-posed-selection-1600x900.png", report)?;
    let state = &mut editor.state;
    (state.cam_yaw, state.cam_pitch, state.cam_target, state.cam_distance, state.scene_is_iso, state.show_gizmos) = saved;
    Ok(())
}

pub(super) fn play(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    let bent = editor.select("Arm_Bent")?;
    let gpu = editor.state.skin_ui.telemetry.get(&bent).copied().ok_or("missing Arm_Bent GPU telemetry")?;
    let range = gpu.palette_range();
    layout(editor, WIDE, 370.0, "game_view", "project");
    let initial = tree(editor, WIDE);
    check_scene_bounds(editor, report)?;
    let body = find_named_rect(&initial, "InspectorBody").ok_or("missing Inspector body")?;
    let card = find_named_rect(&initial, "Skin3dInstanceTelemetry").ok_or("missing skin telemetry card")?;
    let delta = (card.y + card.height - body.y - body.height + 24.0).max(0.0);
    crate::controls_ctx::route_wheel_scroll([body.x + body.width * 0.5, body.y + body.height * 0.5],
        winit::event::MouseScrollDelta::LineDelta(0.0, -(delta / 66.0).ceil()), Some(&initial), &mut editor.state, &mut editor.app);
    let tree = tree(editor, WIDE);
    let card = find_named_rect(&tree, "Skin3dInstanceTelemetry").ok_or("missing scrolled telemetry card")?;
    let mesh = consecutive_labels(&tree, "Skin3dInstanceTelemetry::mesh::");
    let data = consecutive_labels(&tree, "Skin3dInstanceTelemetry::0::");
    let in_view = card.width >= 20.0 && card.height > 0.0 && card.x >= body.x && card.y >= body.y
        && card.x + card.width <= body.x + body.width && card.y + card.height <= body.y + body.height;
    report.check("ui-f30-telemetry", title(&tree, 2) && in_view && gpu.status == me_render::SkinPaletteStatus::Skinned
        && matches!(range.start, 1 | 3) && gpu.joint_count == 2
        && mesh == format!("Shared Mesh #{} · Slot0 48B + Slot1 24B", gpu.mesh_id)
        && data == format!("Joints: 2 · Palette Slice: [{}..{})", range.start, range.end),
        json!({"game": title(&tree, 2), "skin_info": gpu.skin_info, "mesh": mesh, "data": data, "in_view": in_view,
            "card": [card.x, card.y, card.width, card.height], "body": [body.x, body.y, body.width, body.height]}));
    let bounds = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("MrWorldBounds") => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ");
    report.check("ui-f30-posed-bounds", bounds == "Skinned World AABB: C(1.10,0.60,0.00) Sz(1.20,1.20,0.40)", json!(bounds));
    let frame = capture(editor, &tree, WIDE, output, "ui-02-multi-instance-f30-and-telemetry-1600x900.png", report)?;
    check_preview_frame(report, "ui-f30-bent-frame", &tree, WIDE, &frame)?;
    scene_picking(editor, output, report)
}

pub(super) fn animator(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    let size = [1280, 720];
    let bent = editor.select("Arm_Bent")?;
    let mut ctrl = AnimatorController::default();
    ctrl.states.truncate(1);
    ctrl.transitions.clear();
    ctrl.states[0].name = "ActiveBend".into();
    ctrl.default_state = "ActiveBend".into();
    ctrl.current_state = "ActiveBend".into();
    editor.app.world.entity_mut(bent).insert(ctrl);
    editor.state.tools.anim_selected = AnimatorSelection::State(0);
    crate::animator_skin3d_ext::set_motion(&mut editor.state, &mut editor.app, bent, "Bend90".into());
    editor.sync();
    layout(editor, size, 310.0, "animator", "project");
    editor.state.focus_panel = FocusPanel::Animator;
    let tree = tree(editor, size);
    let id = editor.app.world.get::<me_render::MeshRenderer>(bent).ok_or("missing mesh renderer")?.mesh_id;
    let meta = crate::mesh_inspector::resolve_mesh_meta(&editor.state, id).ok_or("missing mesh metadata")?;
    report.check("ui-mesh-statistics", meta.vertex_count == 32 && meta.triangle_count == 20 && meta.vram_bytes == 2544
        && label(&tree, "32 vertices, 20 triangles") && label(&tree, "32v · 20t") && label(&tree, "2.5 KiB"),
        json!({"name": meta.name, "vertices": meta.vertex_count, "triangles": meta.triangle_count, "bytes": meta.vram_bytes}));
    report.check("ui-animator-binding", visible(&tree, "Pick_AnimStateMotion3D") && label(&tree, "ActiveBend")
        && label(&tree, "Bend90") && label(&tree, "bob/spin suppressed"), json!({"motion": crate::animator_skin3d_ext::motion(&editor.state, &editor.app, bent)}));
    let frame = capture(editor, &tree, size, output, "ui-03-animator-clip-binding-1280x720.png", report)?;
    check_preview_frame(report, "ui-skin-preview-frame", &tree, size, &frame)
}

pub(super) fn invalid(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    let size = [1024, 720];
    layout(editor, size, 265.0, "game_view", "project");
    let tree = tree(editor, size);
    let diagnostic = consecutive_labels(&tree, "Skin3dFault::");
    report.check("ui-invalid-static", visible(&tree, "Skin3dFault") && title(&tree, 2) && diagnostic.contains("UnnormalizedWeights")
        && diagnostic.contains("Fallback: static bind pose"), json!({"game": title(&tree, 2), "diagnostic": diagnostic}));
    capture(editor, &tree, size, output, "ui-04-invalid-weights-static-fallback-1024x720.png", report).map(drop)
}
