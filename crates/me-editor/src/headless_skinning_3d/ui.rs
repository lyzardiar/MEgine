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
    crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, w as f32, h as f32)
}

fn capture(editor: &mut Replay, tree: &UiTree, size: [u32; 2], output: &Path, name: &str, report: &mut Report) -> Result {
    let target = OffscreenCaptureTarget::new(&editor.gpu, size[0], size[1]);
    let paint = editor.compositor.collect_ui_paint(tree);
    let (scene, preview, game) = editor.compositor.prepare_views(&mut editor.app, &mut editor.state, &paint);
    let views: Vec<_> = [scene.as_ref(), preview.as_ref(), game.as_ref()].into_iter().enumerate()
        .filter_map(|(id, slot)| slot.map(|(scene, w, h)| (id as u32, scene, *w, *h))).collect();
    editor.compositor.render_frame(&views, crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, size);
    let path = output.join(name);
    let rgba = target.readback_rgba8(&editor.gpu)?;
    image::save_buffer(&path, &rgba, size[0], size[1], image::ColorType::Rgba8)?;
    report.evidence.insert(name.into(), json!({"path": path, "nodes": tree.iter().count(), "viewports": views.iter().map(|(id, _, w, h)| [*id, *w, *h]).collect::<Vec<_>>()}));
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
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "GlbTab_2");
    crate::inspector_skinned_3d::preview_command(&mut editor.state, "GlbClipRow_1");
    crate::inspector_skinned_3d::preview_scrub(&mut editor.state, 0.5);
    let wide = tree(editor, WIDE);
    report.check("ui-importer-animation", rig && visible(&wide, "Slider_GlbPrevTime") && title(&wide, 1)
        && label(&wide, "Bend90") && label(&wide, "0.50s / 1.00s"), json!({"rig": rig, "preview": title(&wide, 1)}));
    capture(editor, &wide, WIDE, output, "ui-01-glb-importer-anim-preview-1600x900.png", report)?;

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
    capture(editor, &narrow, size, output, "ui-05-narrow-880x640-200px-inspector.png", report)
}

pub(super) fn play(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    let entity = editor.select("Arm_Bent")?;
    layout(editor, WIDE, 370.0, "game_view", "project");
    let before = tree(editor, WIDE);
    let card = |tree: &UiTree| find_named_rect(tree, "Skin3dInstanceTelemetry").zip(find_named_rect(tree, "InspectorBody"));
    if let Some((rect, body)) = card(&before) {
        editor.state.insp_scroll = (rect.y + rect.height + 8.0 - body.y - body.height).max(0.0);
    }
    let tree = tree(editor, WIDE);
    let in_view = card(&tree).is_some_and(|(rect, body)| rect.width >= 20.0 && rect.height > 0.0
        && rect.y >= body.y && rect.y + rect.height <= body.y + body.height);
    // F30 shared_mesh already checks the two disjoint ranges. Their owner order can vary.
    let mesh = consecutive_labels(&tree, "Skin3dInstanceTelemetry::mesh::");
    let palette = consecutive_labels(&tree, "Skin3dInstanceTelemetry::0::");
    let gpu = editor.state.skin_ui.telemetry.get(&entity);
    let matches_instance = gpu.is_some_and(|draw| {
        let range = draw.palette_range();
        draw.status == me_render::SkinPaletteStatus::Skinned && draw.joint_count == 2
            && mesh == format!("Shared Mesh #{} · Slot0 48B + Slot1 24B", draw.mesh_id)
            && palette == format!("Joints: 2 · Palette Slice: [{}..{})", range.start, range.end)
    });
    report.check("ui-f30-telemetry", in_view && title(&tree, 2) && matches_instance,
        json!({"game": title(&tree, 2), "in_view": in_view, "mesh": mesh, "palette": palette, "skin_info": gpu.map(|draw| draw.skin_info)}));
    capture(editor, &tree, WIDE, output, "ui-02-multi-instance-f30-and-telemetry-1600x900.png", report)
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
    report.check("ui-animator-binding", visible(&tree, "Pick_AnimStateMotion3D") && label(&tree, "ActiveBend")
        && label(&tree, "Bend90") && label(&tree, "bob/spin suppressed"), json!({"motion": crate::animator_skin3d_ext::motion(&editor.state, &editor.app, bent)}));
    capture(editor, &tree, size, output, "ui-03-animator-clip-binding-1280x720.png", report)
}

pub(super) fn invalid(editor: &mut Replay, output: &Path, report: &mut Report) -> Result {
    let size = [1024, 720];
    layout(editor, size, 265.0, "game_view", "project");
    let tree = tree(editor, size);
    let diagnostic = consecutive_labels(&tree, "Skin3dFault::");
    report.check("ui-invalid-static", visible(&tree, "Skin3dFault") && title(&tree, 2) && diagnostic.contains("UnnormalizedWeights")
        && diagnostic.contains("Fallback: static bind pose"), json!({"game": title(&tree, 2), "diagnostic": diagnostic}));
    capture(editor, &tree, size, output, "ui-04-invalid-weights-static-fallback-1024x720.png", report)
}
