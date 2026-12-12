//! CG-01–07 and CG-11 through the native Inspector, transactions and Scene overlay.

use super::{MAIN, WIDE, Verification, VerifyResult, capture, open, runtime, slot};
use crate::{controls_ctx::{find_named_rect, hover_name}, headless_canvas::auto_layout::{key, redo, undo}, state::{EditorLayout, FocusPanel, FocusedInput, OpenMenu}, theme_ext::pk};
use me_ecs::{Entity, LocalTransform};
use me_scene::{CanvasGroup, RectTransform, SceneName, TransactionLog, capture_scene_document, load_scene_ron, save_scene_ron, scene_record_id};
use me_ui::{DockNode, DockTab, SplitAxis, UiNode, UiRect, UiTree, WidgetKind};
use std::{fs, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

const HINT: &str = "CanvasGroupEffectiveHint";
const SLIDER: &str = "CanvasGroupAlphaSlider";
const ALPHA: &str = "CanvasEdit_CanvasGroupAlpha";
const OUTER: &str = "S3_Nested_OuterGroup";
const NORMAL: &str = "S3_Normal_ChildGroup";

pub(super) fn verify(editor: &mut Verification, output: &Path) -> VerifyResult {
    open(editor, MAIN)?;
    mount(editor);
    println!("CanvasGroup Editor CG-01 PASS: add menu, duplicate guard, one undo and redo");
    open(editor, MAIN)?;
    alpha(editor)?;
    println!("CanvasGroup Editor CG-02 CG-03 PASS: live slider, one transaction, Escape and validation");
    open(editor, MAIN)?;
    feedback(editor);
    narrow(editor, output)?;
    println!("CanvasGroup Editor CG-04 CG-05 CG-06 PASS: state tokens, ancestor attribution, recovery and 200 px geometry");
    open(editor, MAIN)?;
    scene_overlay(editor, output)?;
    println!("CanvasGroup Editor CG-07 PASS: authoring picking, Scene tag and unchanged Game capture");
    persistence(editor, output)?;
    println!("CanvasGroup Editor CG-11 PASS: remove/undo, RON save and reopen");
    Ok(())
}

fn mount(editor: &mut Verification) {
    let entity = editor.app.world.spawn((LocalTransform::default(), SceneName("Verify Empty".into()))).id();
    select_id(editor, entity);
    let before = history(editor);
    add_menu(editor);
    editor.click("Add2D_CanvasGroup");
    assert_eq!(group(editor, entity), CanvasGroup::default(), "CG-01 default group");
    assert!(editor.app.world.get::<RectTransform>(entity).is_some());
    assert!(find_named_rect(&editor.tree(), "Fold_CanvasGroup").is_some());
    assert_eq!(history(editor), before + 1, "CG-01 single transaction");
    add_menu(editor);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, "Add2D_CanvasGroup").is_none(), "CG-01 duplicate action available");
    let disabled = tree.iter().find_map(|(_, node)| {
        let WidgetKind::Label { text, .. } = &node.kind else { return None; };
        (text == "Canvas Group").then(|| tree.get(node.parent?)).flatten().filter(|item| item.name.contains("_Disabled_"))
    }).expect("CG-01 disabled Canvas Group menu row");
    assert!(disabled.children.iter().filter_map(|&id| tree.get(id)).any(|node| matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Already added")));
    editor.click_position(center(disabled.computed_rect));
    assert_eq!(history(editor), before + 1, "CG-01 disabled item changed history");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::AddComponent, "CG-01 Escape returns to the component search");
    assert!(editor.state.submenu_id.is_none(), "CG-01 UI submenu is still open");
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, OpenMenu::None, "CG-01 Escape closes component search before scene undo");
    undo(editor);
    assert!(editor.app.world.get::<CanvasGroup>(entity).is_none() && editor.app.world.get::<RectTransform>(entity).is_none());
    assert_eq!(history(editor), before);
    redo(editor);
    assert_eq!(group(editor, entity), CanvasGroup::default());
    assert!(editor.app.world.get::<RectTransform>(entity).is_some());
}

fn add_menu(editor: &mut Verification) {
    click(editor, "OpenAddCompBtn");
    editor.click("MenuSub_comp-ui");
}

fn alpha(editor: &mut Verification) -> VerifyResult {
    editor.state.scene_is_2d = true;
    let outer = select(editor, OUTER);
    let normal = editor.entity(NORMAL);
    let exempt = editor.entity("S3_Exempt_ChildGroup");
    let before = group(editor, outer);
    let base = history(editor);
    let track = reveal(editor, SLIDER);
    let start = |t: f32| [track.x + track.width * t, track.y + track.height * 0.5];
    let normal_0 = capture(editor, WIDE)?.get_pixel(912, 128).0;
    let exempt_0 = capture(editor, WIDE)?.get_pixel(912, 224).0;
    editor.pointer(start(0.5), ElementState::Pressed);
    let mut previous = before.alpha + 0.001;
    for fraction in [0.4, 0.3, 0.2] {
        editor.move_cursor(start(fraction));
        let alpha = group(editor, outer).alpha;
        assert!(alpha < previous, "CG-02 slider failed to preview at {fraction}");
        previous = alpha;
        assert_eq!(history(editor), base, "CG-02 drag created a transaction before release");
        editor.state.sync_game_slot(&mut editor.app, slot(WIDE));
        assert_eq!(runtime(editor).frame().effective_group(normal).effective_alpha, alpha * 0.5);
        let scene = crate::rect_tool::viewport_frame(&mut editor.app, slot(WIDE), &editor.state);
        assert_eq!(scene.effective_group(normal).effective_alpha, alpha * 0.5);
        assert_eq!(scene.effective_group(exempt).effective_alpha, 0.8);
    }
    let darker = capture(editor, WIDE)?;
    assert!(darker.get_pixel(912, 128).0[1] < normal_0[1], "CG-02 Game pixel did not darken");
    assert_eq!(darker.get_pixel(912, 224).0, exempt_0, "CG-02 exempt pixel changed");
    editor.pointer(start(0.2), ElementState::Released);
    let committed = group(editor, outer);
    assert!(committed.alpha < before.alpha);
    assert_eq!(history(editor), base + 1, "CG-02 release must record one transaction");
    undo(editor);
    assert_eq!(group(editor, outer), before);
    redo(editor);
    assert_eq!(group(editor, outer), committed);
    editor.pointer(start(0.2), ElementState::Pressed);
    editor.move_cursor(start(0.7));
    assert_ne!(group(editor, outer), committed);
    key(editor, KeyCode::Escape, ModifiersState::empty());
    assert_eq!(group(editor, outer), committed, "CG-02 Escape left an uncommitted preview");
    assert_eq!(history(editor), base + 1);
    editor.pointer(start(0.7), ElementState::Released);
    assert_eq!(group(editor, outer), committed);
    assert_eq!(history(editor), base + 1);

    for (input, expected, added) in [("1.5", 1.0f32, 1), ("-0.2", 0.0, 1), ("-0.0", 0.0, 0)] {
        let before = history(editor);
        edit_alpha(editor, input);
        key(editor, KeyCode::Enter, ModifiersState::empty());
        assert_eq!(group(editor, outer).alpha.to_bits(), expected.to_bits(), "CG-03 {input}");
        assert_eq!(history(editor), before + added, "CG-03 history {input}");
    }
    let before = history(editor);
    edit_alpha(editor, "abc");
    assert_eq!(node(&editor.tree(), ALPHA).style.border_color, pk::ERR, "CG-03 invalid draft border");
    key(editor, KeyCode::Enter, ModifiersState::empty());
    assert_eq!(group(editor, outer).alpha.to_bits(), 0.0f32.to_bits());
    assert_eq!(history(editor), before);
    assert_eq!(node(&editor.tree(), ALPHA).style.border_color, pk::ERR, "CG-03 rejected draft flash");
    Ok(())
}

fn feedback(editor: &mut Verification) {
    let variants = [
        ("S1_Ghost_Group", 102, ["Visible: No", "Clickable: Yes", "Blocks: Yes", "Focusable: Yes"], [pk::WARN, pk::OK, pk::OK, pk::OK], "Group·0%"),
        ("S2_BlockerA_Group", 202, ["Visible: 0.60", "Clickable: No", "Blocks: Shield", "Focusable: No"], [pk::INFO, pk::MUTED, pk::WARN, pk::MUTED], "Group·Shield"),
        ("S2_PassB_Group", 220, ["Visible: 0.50", "Clickable: No", "Blocks: Pass", "Focusable: No"], [pk::INFO, pk::MUTED, pk::MUTED, pk::MUTED], "Group·Pass"),
    ];
    for (name, stable_id, labels, colors, badge) in variants {
        let entity = select(editor, name);
        assert_eq!(scene_record_id(&editor.app.world, entity), Some(stable_id));
        assert_capsules(&editor.tree(), HINT, labels, colors);
        let (actual, _) = crate::inspector_canvas_group::hierarchy_badge(group(editor, entity), false);
        assert_eq!(actual, badge, "CG-04 hierarchy badge {name}");
    }
    let keyboard = select(editor, "S4_RaycastScroll_Group");
    click(editor, "CanvasGroupBlocksRaycastsToggle");
    assert_eq!(group(editor, keyboard), CanvasGroup { blocks_raycasts: false, ..Default::default() });
    assert_capsules(&editor.tree(), HINT, ["Visible: 1.00", "Clickable: Pass", "Blocks: Pass", "Focusable: Yes"], [pk::OK, pk::INFO, pk::INFO, pk::OK]);
    undo(editor);

    let child = select(editor, NORMAL);
    let outer = editor.entity(OUTER);
    assert_eq!(group(editor, child).alpha, 0.5);
    let labels = labels_with_prefix(&editor.tree(), "CanvasGroupEffectiveHint::Cause");
    assert!(labels.contains("0.50 (local)") && labels.contains("0.25") && labels.contains("#310"), "CG-05 alpha and source: {labels}");
    let before = history(editor);
    click(editor, "CanvasGroupPingSourceBtn");
    assert_eq!(editor.state.selected, Some(outer), "CG-05 group source selection");
    assert_eq!(history(editor), before);

    let shield = select(editor, "S2_ShieldA_Btn");
    let blocker = editor.entity("S2_BlockerA_Group");
    let tree = editor.tree();
    node(&tree, "CanvasGroupInheritedBanner");
    let labels = labels_with_prefix(&tree, "CanvasGroupInheritedBanner::");
    assert!(labels.contains("#202") && labels.contains("Local Interactable is On"), "CG-05 inherited banner attribution: {labels}");
    click(editor, "CanvasGroupPingSourceBtn");
    assert_eq!(editor.state.selected, Some(blocker));
    select_id(editor, shield);
    click(editor, "CanvasGroupAddExemptBtn");
    assert_eq!(group(editor, shield), CanvasGroup { ignore_parent_groups: true, ..Default::default() });
    assert_eq!(history(editor), before + 1);
    undo(editor);
    assert!(editor.app.world.get::<CanvasGroup>(shield).is_none());
    assert_eq!(history(editor), before);
}

fn narrow(editor: &mut Verification, output: &Path) -> VerifyResult {
    editor.dimensions = [880, 640];
    let width = 880.0 - 3.0;
    let pane = |name| Box::new(DockNode::Tabs { tabs: vec![DockTab::new(name, name, true)], active: 0 });
    editor.state.dock.main = DockNode::Split { axis: SplitAxis::Horizontal, ratio: (width - 200.0) / width,
        first: pane("scene_view"), second: pane("inspector") };
    editor.state.dock.maximized = None;
    select(editor, NORMAL);
    let tree = editor.tree();
    let bounds = node(&tree, "InspectorBody").computed_rect;
    assert!((bounds.width - 200.0).abs() <= 0.5, "CG-06 Inspector width {}", bounds.width);
    let field = within(&tree, bounds, ALPHA, 6.0);
    let slider = within(&tree, bounds, SLIDER, 6.0);
    let label = within(&tree, bounds, "CanvasGroupIgnoreParentToggle::Label", 6.0);
    assert!((field.width - 64.0).abs() <= 0.5 && slider.width >= 183.5 && field.y + field.height <= slider.y + 0.1, "CG-06 alpha rows");
    assert!(label.width >= 125.0 && label.height >= 16.0, "CG-06 Ignore Parent Groups label");
    let capsules = ["Visible: 0.25", "Clickable: No", "Blocks: Pass", "Focusable: No"].map(|label| within(&tree, bounds, &format!("{HINT}::{label}"), 6.0));
    for rect in capsules { assert!(rect.width >= 87.5 && rect.height >= 19.5, "CG-06 capsule {rect:?}"); }
    for row in capsules.chunks_exact(2) {
        assert!((row[0].y - row[1].y).abs() <= 0.1 && row[0].x + row[0].width <= row[1].x, "CG-06 2×2 layout");
    }
    assert!(capsules[0].y + capsules[0].height <= capsules[2].y + 0.1, "CG-06 overlapping capsule rows");
    let buttons = ["CanvasGroupPingSourceBtn", "CanvasGroupQuickExemptBtn", "CanvasGroupRestoreDefaultBtn"].map(|id| within(&tree, bounds, id, 6.0));
    assert!(buttons.windows(2).all(|pair| pair[0].height >= 23.5 && pair[0].y + pair[0].height <= pair[1].y + 0.1), "CG-06 stacked recovery");
    select(editor, "S5_Island_Btn");
    let tree = editor.tree();
    for id in ["Fold_UiButton", "CanvasEdit_ActionTarget", "UiBtnCgOverrideAlphaToggle", "UiBtnCgOverrideInteractableToggle",
        "UiBtnCgInteractableToggle", "UiBtnCgOverrideBlocksToggle", "UiBtnCgOverrideIgnoreToggle"] {
        within(&tree, bounds, id, 0.0);
    }
    fs::write(output.join("editor-inspector-200px.json"), serde_json::to_vec_pretty(&serde_json::json!({
        "window": [880, 640], "inspector": bounds.width, "alpha_field": field.width, "slider": slider.width,
        "capsules": capsules.map(|r| [r.x, r.y, r.width, r.height]), "recovery": buttons.map(|r| [r.x, r.y, r.width, r.height])
    }))?)?;
    editor.dimensions = super::super::DIMENSIONS;
    editor.state.apply_layout(EditorLayout::Default);
    Ok(())
}

fn scene_overlay(editor: &mut Verification, output: &Path) -> VerifyResult {
    use crate::rect_tool_projection::{node_point, scene_camera_plane};
    editor.state.dock.focus_or_open_tab(DockTab::new("scene_view", "Scene", true), &["game_view"]);
    editor.state.scene_is_2d = true;
    editor.state.rect_tool = true;
    editor.state.show_gizmos = true;
    let initial = capture(editor, WIDE)?;
    let mut evidence = Vec::new();
    for (name, badge) in [("S1_Ghost_Btn", "α=0.00 · Clickable · Blocks"), ("S2_OverlayB_Btn", "α=0.50 · Pass")] {
        let entity = select(editor, name);
        assert!(crate::rect_tool::focus(&mut editor.state, &mut editor.app), "CG-07 focus {name} in Scene");
        let viewport = node(&editor.tree(), "scene_view").computed_rect;
        let scene = crate::rect_tool::viewport_frame(&mut editor.app, viewport, &editor.state);
        let canvas_node = scene.node(entity).expect("CG-07 Scene node");
        let plane = scene_camera_plane(&editor.app.world, &scene, canvas_node.canvas, true);
        let p = (me_base::Vec2::from_array(canvas_node.local_rect.min) + me_base::Vec2::from_array(canvas_node.local_rect.max)) * 0.5;
        let point = node_point(&scene, entity, p.to_array(), plane).expect("CG-07 projected Scene point").to_array();
        assert_eq!(crate::rect_tool::pick(&mut editor.app, &editor.state, point, viewport), Some(entity), "CG-07 pick {name}");
        let tree = editor.tree();
        let tag = node(&tree, "scene_view::cg_tag");
        assert!(matches!(&tag.kind, WidgetKind::Label { text, .. } if text == badge), "CG-07 tag for {name}");
        let handle = node(&tree, "scene_view::rect_resize");
        assert_eq!(handle.style.fill_color[3], 1.0, "CG-07 Scene handle opacity");
        assert_eq!(handle.style.corner_radius, 0.0, "CG-07 Scene handle corners");
        assert!(tag.style.overlay && tag.computed_rect.height <= 18.0, "CG-07 compact Scene-only tag");
        assert!(capture(editor, WIDE)? == initial, "CG-07 Scene overlay leaked into Game");
        evidence.push(serde_json::json!({"entity": name, "tag": badge, "pick": point, "game_equal": true}));
    }
    fs::write(output.join("editor-scene-isolation.json"), serde_json::to_vec_pretty(&evidence)?)?;
    Ok(())
}

fn persistence(editor: &mut Verification, output: &Path) -> VerifyResult {
    let parent = select(editor, OUTER);
    let child = editor.entity(NORMAL);
    let original = group(editor, parent);
    let before_history = history(editor);
    let before = capture_scene_document(&mut editor.app.world, "Canvas Group");
    let initial = capture(editor, WIDE)?;
    click(editor, "CompMenu_CanvasGroup");
    editor.click("Remove2D_CanvasGroup");
    assert!(editor.app.world.get::<CanvasGroup>(parent).is_none() && editor.app.world.get::<RectTransform>(parent).is_some());
    editor.state.sync_game_slot(&mut editor.app, slot(WIDE));
    let state = runtime(editor).frame().effective_group(child);
    assert_eq!((state.effective_alpha, state.effective_interactable, state.effective_blocks_raycasts), (0.5, true, true));
    assert_eq!(history(editor), before_history + 1);
    assert!(capture(editor, WIDE)?.get_pixel(912, 128).0[1] > initial.get_pixel(912, 128).0[1]);
    undo(editor);
    assert_eq!(group(editor, parent), original);
    assert_eq!(capture_scene_document(&mut editor.app.world, "Canvas Group"), before, "CG-11 remove/undo topology");
    assert!(capture(editor, WIDE)? == initial, "CG-11 undo Game pixels");
    let scene = "assets/canvas-group/scenes/Reopened.mscene.ron";
    let path = editor.state.project_root.join(scene);
    save_scene_ron(&path, &before)?;
    assert_eq!(load_scene_ron(&path)?, before);
    open(editor, scene)?;
    assert_eq!(capture_scene_document(&mut editor.app.world, "Canvas Group"), before, "CG-11 Editor reopen");
    assert!(capture(editor, WIDE)? == initial, "CG-11 reopen Game pixels");
    fs::write(output.join("editor-persistence.txt"), "CanvasGroup RON and reopened Game pixels equal after one undo.\n")?;
    Ok(())
}

fn edit_alpha(editor: &mut Verification, text: &str) {
    click(editor, ALPHA);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    editor.controls.handle_ime_commit(text, &mut editor.state);
}

fn within(tree: &UiTree, bounds: UiRect, id: &str, right: f32) -> UiRect {
    let rect = node(tree, id).computed_rect;
    assert!(rect.x >= bounds.x - 0.5 && rect.x + rect.width <= bounds.x + bounds.width - right + 0.5 && rect.width > 0.0, "CG-06 {id}: {rect:?} outside {bounds:?}");
    rect
}

fn assert_capsules(tree: &UiTree, id: &str, labels: [&str; 4], colors: [[f32; 4]; 4]) {
    for (label, color) in labels.into_iter().zip(colors) {
        let node = node(tree, &format!("{id}::{label}"));
        assert!(matches!(&node.kind, WidgetKind::Label { text, .. } if text == label), "CG-04 visible state {label}");
        assert_eq!((node.style.border_color, node.style.text_color), (color, color), "CG-04 token {label}");
    }
}

fn labels_with_prefix(tree: &UiTree, prefix: &str) -> String {
    tree.iter().filter(|(_, n)| n.name.starts_with(prefix)).filter_map(|(_, n)| match &n.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()), _ => None,
    }).collect::<Vec<_>>().join(" ")
}

fn group(editor: &Verification, entity: Entity) -> CanvasGroup { *editor.app.world.get(entity).expect("CanvasGroup") }

fn select(editor: &mut Verification, name: &str) -> Entity {
    let entity = editor.entity(name);
    select_id(editor, entity);
    entity
}

fn select_id(editor: &mut Verification, entity: Entity) {
    editor.state.select_entity(Some(entity), &editor.app);
    editor.state.focus_panel = FocusPanel::Hierarchy;
    editor.state.insp_scroll = 0.0;
}

fn history(editor: &Verification) -> usize { editor.app.world.resource::<TransactionLog>().undo_len() }

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a UiNode {
    tree.iter().find_map(|(_, node)| (node.name == id).then_some(node)).unwrap_or_else(|| panic!("missing widget {id}"))
}

fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }

fn reveal(editor: &mut Verification, id: &str) -> UiRect {
    let tree = editor.tree();
    let body = node(&tree, "InspectorBody").computed_rect;
    let y = center(node(&tree, id).computed_rect)[1];
    if !(body.y + 4.0..=body.y + body.height - 4.0).contains(&y) {
        editor.state.insp_scroll = (editor.state.insp_scroll + y - (body.y + body.height * 0.5)).max(0.0);
    }
    node(&editor.tree(), id).computed_rect
}

fn click(editor: &mut Verification, id: &str) {
    let [x, y] = center(reveal(editor, id));
    assert_eq!(hover_name(&editor.tree(), x, y), id, "Inspector hit {id}");
    editor.click_position([x, y]);
}
