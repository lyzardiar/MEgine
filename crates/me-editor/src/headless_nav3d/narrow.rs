//! Whole-window Navigation and Inspector replay with optional offscreen frames.
mod link;
pub(super) use link::verify as verify_links;

use super::{Editor, MESH, Result, SCENE, SIDE, feedback, reports, require, views::WindowCapture};
use crate::{controls::EditorInputController, controls_ctx::hover_name, dock_host::DOCK_SPLIT_PX, keyboard::EditorKeyInput, nav_panel::Tab, workspace::find_rect};
use me_scene::{NavMeshAssetStatus3D as Asset, NavPathStatus3D as Status};
use me_ui::{DockNode, DockTab, SplitAxis, UiNodeId, UiRect, UiTree, WidgetKind};
use std::fs;
use winit::{event::MouseScrollDelta, keyboard::KeyCode};

pub(super) const WINDOW_SIZE: [u32; 2] = [880, 640];
const WIDTH: f32 = WINDOW_SIZE[0] as f32;
const HEIGHT: f32 = WINDOW_SIZE[1] as f32;
const HIERARCHY: f32 = 300.0;
const COLUMN: f32 = 200.0;
const SCENE_WIDTH: f32 = WIDTH - HIERARCHY - 2.0 * DOCK_SPLIT_PX - COLUMN;

pub(super) fn verify(editor: &mut Editor, mut capture: Option<WindowCapture<'_>>) -> Result {
    expect_paths(editor, &["n3-b2", "n4-a"])?;
    if let Some(capture) = &mut capture { target_island_frame(editor, capture)?; }
    window(editor, capture.as_mut())?;
    let project = editor.state.project_root.clone();
    let original_binary = fs::read(project.join(MESH))?;
    let metadata = fs::read(project.join(SIDE))?;
    let scene_path = project.join(SCENE);
    let mut scene = me_scene::load_scene_ron(&scene_path)?;
    scene.entities.iter_mut().find(|row| row.stable_id == 24).ok_or("fixture door #24 missing")?.active = true;
    me_scene::save_scene_ron(&scene_path, &scene)?;
    *editor = Editor::open(&project)?;
    dock(editor, false);
    require(editor.registry().status == Asset::StaleGeometry, "sealed door must mark the mesh stale")?;
    let tree = layout(editor);
    let viewport = scene_rect(&tree)?;
    let bar = rect(&tree, "NavSceneOverlayBar")?;
    require((right(viewport) - right(bar) - 8.0).abs() < 0.1 && (bottom(viewport) - bottom(bar) - 8.0).abs() < 0.1,
        format!("stale overlay is not in the Scene lower right: {bar:?} within {viewport:?}"))?;
    let mut previous = bar.x;
    for id in ["NavSceneOverlayBar::stale", "NavSceneQuickRebakeBtn", "NavOverlayMeshToggle", "NavOverlayIslandsToggle", "NavOverlayPathToggle"] {
        let item = rect(&tree, id)?;
        require(previous <= item.x + 0.1 && right(item) <= right(bar) + 0.1 && vertical_contains(bar, item),
            format!("stale overlay child is out of order or clipped: {id} {item:?}"))?;
        previous = right(item);
    }
    for id in ["NavSceneOverlayBar::stale", "NavSceneQuickRebakeBtn::lbl", "NavOverlayMeshToggle::lbl", "NavOverlayIslandsToggle::lbl", "NavOverlayPathToggle::lbl"] {
        let node = tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).ok_or_else(|| format!("missing {id}"))?;
        check_label(node)?;
    }
    let button = rect(&tree, "NavSceneQuickRebakeBtn")?;
    let [x, y] = center(button);
    let command = hover_name(&tree, x, y);
    require(command == "NavSceneQuickRebakeBtn", format!("Rebake center hits {command:?}"))?;
    if let Some(capture) = &mut capture {
        frame_station(editor, [-18., 0., -4.], 18.0);
        let tree = layout(editor);
        capture.save(editor, &tree, scene_rect(&tree)?, "nvu-09-stale-scene.png")?;
    }
    let history = |e: &Editor| e.app.world.resource::<me_scene::transaction::TransactionLog>().undo_len();
    let before = history(editor);
    editor.command(&command)?;
    let revised_guid = editor.registry().active_guid.ok_or("rebake did not supply a GUID")?;
    let revised_path = editor.registry().active_path.clone();
    let revised_binary = fs::read(project.join(&revised_path))?;
    let revised_sidecar = me_asset::AssetMeta::sidecar_path(&project.join(&revised_path));
    let revised_metadata = fs::read(&revised_sidecar)?;
    require(editor.registry().status == Asset::Ready && revised_guid != super::GUID && revised_path != MESH
        && history(editor) == before + 1 && original_binary != revised_binary
        && editor.registry().loaded_mesh.as_ref().is_some_and(|mesh| mesh.baked().island_count == 4)
        && fs::read(project.join(MESH))? == original_binary && fs::read(project.join(SIDE))? == metadata,
        "Scene Rebake must bind a new file pair in one transaction, preserve the old files and bake four islands")?;
    require(find_rect(&layout(editor), "NavSceneQuickRebakeBtn").is_none(), "stale action remained after Rebake")?;
    require(editor.state.undo(&mut editor.app).is_some(), "rebake Undo failed")?;
    editor.refresh();
    require(editor.registry().active_guid == Some(super::GUID) && editor.registry().status == Asset::StaleGeometry,
        "Undo did not restore the original binding and mesh")?;
    require(editor.state.redo(&mut editor.app).is_some(), "rebake Redo failed")?;
    editor.refresh();
    require(editor.registry().active_guid == Some(revised_guid) && editor.registry().status == Asset::Ready,
        "Redo did not restore the newer binding and mesh")?;
    editor.command("NavBakeBtn")?;
    require(history(editor) == before + 1 && editor.registry().active_guid == Some(revised_guid), "identical rebake created a new revision")?;
    surface_removal(editor)?;
    require(fs::read(&revised_sidecar)? == revised_metadata && fs::read(project.join(&revised_path))? == revised_binary,
        "Undo, Redo or removal changed the newer asset pair")?;
    println!("NVU-09 · 880×640 Scene {viewport:?} · lower-right badge and Rebake before three toggles · Ready · four islands · reversible binding");
    expect_paths(editor, &["n2-b"])
}

fn surface_removal(editor: &mut Editor) -> Result {
    let surface = editor.entity(3)?;
    editor.state.select_entity(Some(surface), &editor.app);
    dock(editor, true);
    require(find_rect(&layout(editor), "CompMenu_NavSurface3D").is_some(), "Surface Inspector menu missing")?;
    editor.command("CompMenu_NavSurface3D")?;
    require(crate::context_menus::build_component_context_menu(&editor.state, &editor.app).iter().any(|item|
        matches!(item, crate::menu_engine::MenuEntry::Item { id, enabled: true, .. } if id == "CompCtx_Remove")), "Surface removal entry is disabled")?;
    let before = editor.app.world.get::<me_scene::NavMeshSurface3D>(surface).cloned().ok_or("Surface missing before removal")?;
    editor.command("CompCtx_Remove")?;
    editor.state.close_menus();
    require(editor.app.world.get::<me_scene::NavMeshSurface3D>(surface).is_none() && editor.registry().active_surface.is_none(),
        "Remove did not detach the component and clear the active surface")?;
    require(editor.state.undo(&mut editor.app).is_some(), "Surface removal Undo failed")?;
    editor.refresh();
    require(editor.app.world.get::<me_scene::NavMeshSurface3D>(surface) == Some(&before) && editor.registry().status == Asset::Ready,
        "Undo did not restore the complete component and its baked mesh")?;
    require(editor.state.redo(&mut editor.app).is_some(), "Surface removal Redo failed")?;
    require(editor.app.world.get::<me_scene::NavMeshSurface3D>(surface).is_none(), "Redo did not detach the component")?;
    require(editor.state.undo(&mut editor.app).is_some(), "Surface removal Undo after Redo failed")?;
    editor.command("NavClearBtn")?;
    editor.command("NavBakeBtn")?;
    let fresh = editor.app.world.get::<me_scene::NavMeshSurface3D>(surface).cloned().ok_or("Surface missing after baking without a binding")?;
    require(fresh.asset_guid.is_some() && fresh.asset_guid != before.asset_guid, "Bake without a binding did not select a fresh asset")?;
    require(editor.state.undo(&mut editor.app).is_some(), "Unbound bake Undo failed")?;
    require(editor.app.world.get::<me_scene::NavMeshSurface3D>(surface).is_some_and(|s| s.asset_guid.is_none()), "Undo Bake did not restore the unbound component")?;
    require(editor.state.redo(&mut editor.app).is_some(), "Unbound bake Redo failed")?;
    require(editor.app.world.get::<me_scene::NavMeshSurface3D>(surface) == Some(&fresh), "Redo did not restore the first bake binding")?;
    require(editor.state.undo(&mut editor.app).is_some() && editor.state.undo(&mut editor.app).is_some(), "Could not restore the original Surface binding")?;
    editor.refresh();
    dock(editor, false);
    Ok(())
}

fn expect_paths(editor: &mut Editor, cases: &[&str]) -> Result {
    editor.command("Win_Navigation")?;
    editor.command("NavTab_PathPreview")?;
    editor.state.nav.enabled = true;
    editor.state.scene_is_2d = false;
    editor.state.show_gizmos = true;
    for (case, query, expected) in reports::course().filter(|(case, _, _)| cases.contains(case)) {
        require(expected == Status::Unreachable, "expected a strict cross-island fixture")?;
        editor.state.nav.start = query.start.into();
        editor.state.nav.goal = query.goal.into();
        editor.state.nav.options = query.options;
        feedback::preview(editor, case, expected)?;
    }
    Ok(())
}

fn target_island_frame(editor: &mut Editor, capture: &mut WindowCapture<'_>) -> Result {
    dock(editor, false);
    editor.state.nav.scroll = 0.0;
    frame_station(editor, ((editor.state.nav.start + editor.state.nav.goal) * 0.5).to_array(), 47.0);
    let mut controls = EditorInputController::default();
    let tree = layout(editor);
    scroll_panel(editor, &mut controls, &tree, -100.0)?;
    let tree = layout(editor);
    let panel = rect(&tree, "NavPanelScroll")?;
    let lines = tree.iter().filter(|(_, node)| node.name.starts_with("NavPreviewResultCard"));
    let mut count = 0;
    for (_, node) in lines {
        count += 1;
        require(vertical_contains(panel, node.computed_rect), format!("{} outside the visible result card area", node.name))?;
        check_label(node)?;
    }
    require(count > 0, "target island result card missing from window")?;
    capture.save(editor, &tree, scene_rect(&tree)?, "nvu-07-target-island.png")
}

fn frame_station(editor: &mut Editor, target: [f32; 3], distance: f32) {
    editor.state.cam_target = target.into();
    editor.state.cam_yaw = 0.0;
    editor.state.cam_pitch = -1.22;
    editor.state.cam_distance = distance;
    editor.state.scene_is_iso = true;
}

fn dock(editor: &mut Editor, inspector: bool) {
    let tab = |id, title| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(id, title, true)], active: 0 });
    editor.state.show_activity_bar = false;
    editor.state.dock.maximized = None;
    editor.state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: (HIERARCHY + 0.25) / (WIDTH - DOCK_SPLIT_PX),
        first: tab("hierarchy", "Hierarchy"),
        second: Box::new(DockNode::Split {
            axis: SplitAxis::Horizontal, ratio: (SCENE_WIDTH + 0.25) / (SCENE_WIDTH + COLUMN),
            first: tab("scene_view", "Scene"),
            second: if inspector { tab("inspector", "Inspector") } else { tab("ai_navigation", "Navigation") },
        }),
    };
    editor.state.scene_is_2d = false;
    editor.state.show_gizmos = true;
}

fn window(editor: &mut Editor, capture: Option<&mut WindowCapture<'_>>) -> Result {
    let mut controls = EditorInputController::default();
    dock(editor, false);
    editor.state.nav.enabled = true;
    editor.state.nav.start = [-45.8, 0.0, 4.0].into();
    for (tab, sample) in [(Tab::Bake, "NavBakeBtn"), (Tab::Object, "NavObjStaticToggle"), (Tab::PathPreview, "NavPreviewStart_X")] {
        editor.state.selected = Some(editor.entity(24)?);
        editor.state.nav.tab = tab;
        editor.state.nav.scroll = 0.0;
        if tab == Tab::Bake { editor.command("NavBoundsOverrideToggle")?; }
        let tree = layout(editor);
        if tab == Tab::Bake {
            check_axes(&tree, "NavField_BoundsMin")?;
            check_axes(&tree, "NavField_BoundsMax")?;
            let clear = rect(&tree, "NavClearBtn")?;
            let bake = rect(&tree, "NavBakeBtn")?;
            require(bottom(clear) <= bake.y && clear.width >= 168.0 && bake.width >= 168.0, "Bake actions must stack at full width")?;
        } else if tab == Tab::PathPreview {
            for prefix in ["NavPreviewStart", "NavPreviewGoal", "NavPreviewExtents"] { check_axes(&tree, prefix)?; }
        }
        probe(editor, &mut controls, tree, "NavPanel", "NavPanelScroll", sample)?;
        if tab == Tab::Bake {
            editor.state.undo(&mut editor.app);
            editor.refresh();
        }
    }
    let tree = layout(editor);
    scroll_panel(editor, &mut controls, &tree, 100.0)?;
    require(editor.state.nav.scroll == 0.0, "wheel must return Preview to the top")?;
    let tree = layout(editor);
    scroll_panel(editor, &mut controls, &tree, -0.5)?;
    let scroll = editor.state.nav.scroll;
    require(scroll > 0.0, "Preview wheel must move the 200 px panel")?;
    let tree = layout(editor);
    let input = rect(&tree, "NavPreviewStart_X")?;
    require(vertical_contains(rect(&tree, "NavPanelScroll")?, input), "Start X must be fully visible after scrolling")?;
    let [x, y] = center(input);
    let field = hover_name(&tree, x, y);
    require(field == "NavPreviewStart_X", format!("Start X center hits {field:?}"))?;
    editor.command(&field)?;
    let selected = editor.state.selected;
    let tool = (editor.state.gizmo_mode, editor.state.rect_tool);
    let camera = (editor.state.cam_target, editor.state.cam_yaw, editor.state.cam_pitch);
    let undo = editor.app.world.resource::<me_scene::transaction::TransactionLog>().undo_len();
    for code in [KeyCode::KeyQ, KeyCode::KeyW, KeyCode::KeyE, KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyF, KeyCode::Delete, KeyCode::Backspace] {
        controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
        require(editor.state.selected == selected && (editor.state.gizmo_mode, editor.state.rect_tool) == tool
            && (editor.state.cam_target, editor.state.cam_yaw, editor.state.cam_pitch) == camera
            && editor.app.world.resource::<me_scene::transaction::TransactionLog>().undo_len() == undo
            && editor.state.numeric_field.as_deref() == Some(&field), format!("{code:?} escaped the focused Nav field"))?;
    }
    require(editor.state.numeric_draft.is_empty(), "Backspace must clear the initially selected value")?;
    controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some("-45.8000") }, &mut editor.state, &mut editor.app, None);
    require(editor.state.numeric_draft == "-45.8000", "focused Start X did not receive numeric text")?;
    controls.route_key(EditorKeyInput { code: Some(KeyCode::Backspace), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    require(editor.state.numeric_draft == "-45.800", "Backspace must erase one digit after selection is cleared")?;
    if let Some(capture) = capture {
        frame_station(editor, [-45.8, 0., 4.], 22.0);
        let tree = layout(editor);
        capture.save(editor, &tree, scene_rect(&tree)?, "nvu-12-narrow-panel.png")?;
    }
    crate::nav_actions::finish_field(&mut editor.state, &mut editor.app, false);
    println!("NVU-12 · 200 px Preview scrolled {scroll} px · Start X hit · Q/W/E/R/T/F/Delete/Backspace isolated · Backspace cleared selection, then -45.8000 → -45.800");

    dock(editor, true);
    for (owner, body, prefix) in [(3, "Fold_NavSurface3DBody", "NavField_MaxSlope"), (11, "Fold_NavAgent3DBody", "NavAgent_Speed")] {
        let entity = editor.entity(owner)?;
        editor.state.selected = Some(entity);
        editor.state.insp_scroll = 0.0;
        let tree = layout(editor);
        probe(editor, &mut controls, tree, body, "InspectorBody", &format!("{prefix}@{}", entity.to_bits()))?;
    }
    Ok(())
}

fn scroll_panel(editor: &mut Editor, controls: &mut EditorInputController, tree: &UiTree, lines: f32) -> Result {
    controls.cursor_px = center(rect(tree, "NavPanelScroll")?);
    controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(tree), &mut editor.state, &mut editor.app);
    Ok(())
}

fn scene_rect(tree: &UiTree) -> Result<UiRect> {
    let viewport = rect(tree, "scene_view")?;
    require(viewport.width == SCENE_WIDTH && viewport.height > 0.0 && viewport.x == HIERARCHY + DOCK_SPLIT_PX && viewport.y >= 0.0
        && right(viewport) <= WIDTH && bottom(viewport) <= HEIGHT, format!("expected a {SCENE_WIDTH} px Scene in the 880×640 window, got {viewport:?}"))?;
    Ok(viewport)
}

fn layout(editor: &mut Editor) -> UiTree {
    crate::workspace::build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut editor.app, &editor.state, WIDTH, HEIGHT)
}

fn probe(editor: &mut Editor, controls: &mut EditorInputController, mut tree: UiTree, scope: &str, scroll: &str, sample: &str) -> Result {
    let viewport = rect(&tree, scroll)?;
    require((viewport.width - COLUMN).abs() < 0.1 && right(viewport) <= WIDTH + 0.1 && bottom(viewport) <= HEIGHT + 0.1,
        format!("{scroll} is not a 200 px column in the 880×640 window: {viewport:?}"))?;
    let root = tree.iter().find(|(_, node)| node.name == scope).map(|(id, _)| id).ok_or_else(|| format!("missing {scope}"))?;
    let mut buttons = Vec::new();
    let mut labels = 0;
    for (_, node) in tree.iter().filter(|(_, node)| belongs(&tree, root, node.parent)) {
        let bounds = node.computed_rect;
        if matches!(node.kind, WidgetKind::Label { .. }) {
            labels += 1;
            check_label(node)?;
            require(bounds.x >= viewport.x - 0.1 && right(bounds) <= right(viewport) + 0.1,
                format!("{scope} label exceeds column: {} {bounds:?}", node.name))?;
        } else if matches!(node.kind, WidgetKind::Button { .. }) {
            require(bounds.width >= 20.0 && bounds.height >= 20.0
                && bounds.x >= viewport.x - 0.1 && right(bounds) <= right(viewport) + 0.1,
                format!("{scope} control is clipped or too small: {} {bounds:?}", node.name))?;
            buttons.push((node.name.clone(), bounds));
        }
    }
    require(labels > 0 && buttons.iter().any(|(name, _)| name == sample), format!("{scope} did not exercise {sample}"))?;
    for (index, (name, bounds)) in buttons.iter().enumerate() {
        for (other_name, other) in &buttons[..index] {
            require(right(*bounds) <= other.x + 0.1 || right(*other) <= bounds.x + 0.1
                || bottom(*bounds) <= other.y + 0.1 || bottom(*other) <= bounds.y + 0.1,
                format!("{scope} {name} overlaps {other_name}"))?;
        }
        let mut item = rect(&tree, name)?;
        let scrolls = bounds.y >= viewport.y - 0.1;
        if scrolls && !vertical_contains(viewport, item) {
            controls.cursor_px = center(viewport);
            let lines = (center(viewport)[1] - center(item)[1]) / 66.0;
            controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, lines), Some(&tree), &mut editor.state, &mut editor.app);
            tree = layout(editor);
            item = rect(&tree, name)?;
        }
        let [x, y] = center(item);
        require((!scrolls || vertical_contains(viewport, item)) && hover_name(&tree, x, y) == *name,
            format!("{scope} {name} is unreachable after scrolling: {item:?}"))?;
    }
    println!("NVU-12 · 880×640 · 200 px · {scope}/{sample} · {} controls · {labels} text labels", buttons.len());
    Ok(())
}

fn check_label(node: &me_ui::UiNode) -> Result {
    let WidgetKind::Label { text, font_size } = &node.kind else { return Err(format!("{} is not a label", node.name).into()); };
    require(crate::kit::measure(text, *font_size, node.style.font) <= node.computed_rect.width + 0.5,
        format!("text clips at {} {:?}: {text}", node.name, node.computed_rect))
}

fn check_axes(tree: &UiTree, prefix: &str) -> Result {
    let mut previous = 0.0;
    for axis in ["X", "Y", "Z"] {
        let field = rect(tree, &format!("{prefix}_{axis}"))?;
        require(field.width >= 150.0 && field.y >= previous, format!("{prefix} {axis} is not a full-width axis row: {field:?}"))?;
        previous = bottom(field);
    }
    Ok(())
}

fn belongs(tree: &UiTree, root: UiNodeId, mut parent: Option<UiNodeId>) -> bool {
    while let Some(id) = parent {
        if id == root { return true; }
        parent = tree.get(id).and_then(|node| node.parent);
    }
    false
}

fn rect(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_rect(tree, id).ok_or_else(|| format!("missing {id}").into())
}

fn right(r: UiRect) -> f32 { r.x + r.width }
fn bottom(r: UiRect) -> f32 { r.y + r.height }
fn center(r: UiRect) -> [f32; 2] { [r.x + r.width * 0.5, r.y + r.height * 0.5] }
fn vertical_contains(outer: UiRect, inner: UiRect) -> bool { inner.y >= outer.y - 0.1 && bottom(inner) <= bottom(outer) + 0.1 }
