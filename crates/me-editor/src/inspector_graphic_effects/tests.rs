use super::*;
use crate::{controls::EditorInputController, controls_ctx::hover_name, keyboard::EditorKeyInput, workspace::find_rect};
use me_ecs::{LocalTransform, ParentEntity};
use me_scene::{PrefabAsset, PrefabInstanceNode, PrefabSourceRef, RectTransform, SceneName, TransactionLog, UiCanvas};
use me_ui::{UiStyle, UiTree, WidgetKind};
use winit::{event::{ElementState, MouseButton}, keyboard::{KeyCode, ModifiersState}};

struct Fixture { app: App, state: EditorState, input: EditorInputController, canvas: Entity, entity: Entity }

impl Fixture {
    fn new() -> Self {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.new_2d_scene(&mut app);
        let canvas = app.world.spawn((SceneName("Effects Canvas".into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id();
        let entity = app.world.spawn((SceneName("Host".into()), LocalTransform::IDENTITY, ParentEntity(canvas),
            RectTransform { size_delta: [40.0, 24.0], ..Default::default() }, UiImage::default())).id();
        state.select_entity(Some(entity), &app);
        state.focus_panel = FocusPanel::Inspector;
        Self { app, state, input: EditorInputController::default(), canvas, entity }
    }

    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn form(&mut self) -> UiTree {
        let mut tree = UiTree::new();
        let root = tree.spawn("Window", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
        let panel = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, 200.0, 640.0);
        tree.set_style(panel, UiStyle { absolute_pos: Some([680.0, 0.0]), ..tree.get(panel).unwrap().style });
        tree.add_child(root, panel);
        tree.set_root(root);
        tree.compute_layout(880.0, 640.0);
        if self.state.open_menu != OpenMenu::None {
            crate::menus::attach_active_popover(&mut tree, root, &mut self.app, &self.state, 880.0, 640.0);
            tree.compute_layout(880.0, 640.0);
        }
        tree
    }

    fn history(&self) -> (usize, usize) {
        let log = self.app.world.resource::<TransactionLog>();
        (log.undo_len(), log.redo_len())
    }

    fn shadow(&self) -> UiShadow { *self.app.world.get::<UiShadow>(self.entity).unwrap() }

    fn key(&mut self, code: KeyCode, text: Option<&str>) {
        for pressed in [true, false] {
            self.input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: if pressed { text } else { None } }, &mut self.state, &mut self.app, None);
        }
    }

    fn mouse(&mut self, tree: &UiTree, point: [f32; 2], button: MouseButton, phase: ElementState) {
        self.input.handle_cursor_moved(point[0], point[1], Some(tree), &mut self.state, &mut self.app);
        self.input.handle_mouse_button(button, phase, tree, &mut self.state, &mut self.app, None);
    }

    fn click(&mut self, tree: &UiTree, id: &str, button: MouseButton) {
        let point = center(tree, id);
        for phase in [ElementState::Pressed, ElementState::Released] { self.mouse(tree, point, button, phase); }
    }

    fn value(&mut self, id: &str, text: &str) {
        self.command(id);
        self.key(KeyCode::Digit1, Some(text));
        self.key(KeyCode::Enter, None);
    }
}

fn center(tree: &UiTree, id: &str) -> [f32; 2] {
    let rect = find_rect(tree, id).unwrap_or_else(|| panic!("missing {id}"));
    [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]
}

fn node<'a>(tree: &'a UiTree, id: &str) -> &'a me_ui::UiNode {
    tree.iter().find(|(_, node)| node.name == id).unwrap_or_else(|| panic!("missing {id}")).1
}

#[test]
fn cge_editor_admission_context_and_restoration() {
    let mut f = Fixture::new();
    let e = f.entity;
    assert_eq!(add_reason(Kind::Shadow, &f.app.world, Some(e)), None);
    f.app.world.entity_mut(e).insert(UiText::default());
    assert_eq!(add_reason(Kind::Shadow, &f.app.world, Some(e)), Some("Choose one graphic on this node"));
    assert!(entries(&f.state, &f.app, Some(e)).all(|entry| matches!(entry,
        MenuEntry::Item { enabled: false, shortcut, .. } if shortcut == "Choose one graphic on this node")));
    f.command("Add2D_Shadow");
    assert_eq!(f.history(), (0, 0));
    f.app.world.entity_mut(e).remove::<UiImage>();
    assert_eq!(add_reason(Kind::Shadow, &f.app.world, Some(e)), None);
    f.app.world.entity_mut(e).remove::<ParentEntity>();
    assert_eq!(add_reason(Kind::Shadow, &f.app.world, Some(e)), Some("Requires a Canvas Image or Text"));
    f.app.world.entity_mut(e).insert(ParentEntity(f.canvas));
    f.command("Add2D_Shadow");
    f.command("Add2D_Outline");
    assert_eq!(add_reason(Kind::Shadow, &f.app.world, Some(e)), Some("Already added"));
    assert_eq!(f.history(), (2, 0));
    f.command("UiShadowEnabled");
    assert!(!f.shadow().enabled);
    f.app.world.entity_mut(e).remove::<UiText>();
    let tree = f.form();
    assert!(find_rect(&tree, "Fold_UiShadow::Inactive").is_some());
    assert!(!f.shadow().enabled);
    f.app.world.entity_mut(e).insert(UiImage::default());
    assert!(find_rect(&f.form(), "Fold_UiShadow::Inactive").is_none());

    f.command("CompMenu_UiShadow");
    f.command("CompCtx_Reset");
    assert_eq!(f.shadow(), UiShadow::default());
    f.command("CompCtx_Reset");
    assert_eq!(f.history(), (4, 0));
    f.command("CompCtx_Remove");
    assert!(f.app.world.get::<UiShadow>(e).is_none());
    assert!(f.app.world.get::<UiOutline>(e).is_some());
    f.state.undo(&mut f.app).unwrap();
    assert_eq!(f.shadow(), UiShadow::default());
    f.state.redo(&mut f.app).unwrap();
    assert!(f.app.world.get::<UiShadow>(e).is_none());
}

#[test]
fn cge_editor_200px_targets_and_picker_keyboard() {
    let mut f = Fixture::new();
    f.command("Add2D_Shadow");
    f.command("Add2D_Outline");
    let expected = ["Fold_UiShadow", "UiShadowEnabled", "CompMenu_UiShadow", "OpenColor_UiShadow", "CgeOffsetX", "CgeOffsetY", "CgeSoftness",
        "Fold_UiOutline", "UiOutlineEnabled", "CompMenu_UiOutline", "OpenColor_UiOutline", "CgeWidth"];
    let tree = f.form();
    f.state.insp_scroll = (find_rect(&tree, "Fold_UiShadow").unwrap().y - 180.0).max(0.0);
    f.state.show_activity_bar = false;
    use me_ui::{DockNode, DockTab, SplitAxis};
    f.state.dock.main = DockNode::Split {
        axis: SplitAxis::Horizontal, ratio: 677.5 / 877.0,
        first: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("scene_view", "Scene", true)], active: 0 }),
        second: Box::new(DockNode::Tabs { tabs: vec![DockTab::new("inspector", "Inspector", true)], active: 0 }),
    };
    let theme = crate::theme_ext::build_ide_theme();
    let tree = crate::workspace::build_editor_ui_tree(&theme, &mut f.app, &f.state, 880.0, 640.0);
    let tab = f.state.canvas_tab_order.borrow().1.iter().filter_map(|(name, _)| is_control(name).then_some(name.as_str())).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(tab, expected);
    let mut rects = Vec::new();
    for id in expected {
        let rect = find_rect(&tree, id).unwrap();
        let [x, y] = center(&tree, id);
        assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 680.0 && rect.x + rect.width <= 880.0, "{id} {rect:?}");
        assert_eq!(hover_name(&tree, x, y), id);
        if id.starts_with("Cge") { assert!(rect.width >= 64.0); }
        for (other, bounds) in &rects {
            let bounds: &me_ui::UiRect = bounds;
            assert!(rect.x + rect.width <= bounds.x || bounds.x + bounds.width <= rect.x || rect.y + rect.height <= bounds.y || bounds.y + bounds.height <= rect.y, "{id} overlaps {other}");
        }
        rects.push((id, rect));
    }
    assert_eq!(find_rect(&tree, "OpenColor_UiShadow").unwrap().width, 184.0);
    f.state.canvas_controls.focus = Some("CompMenu_UiShadow".into());
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.canvas_controls.focus.as_deref(), Some("OpenColor_UiShadow"));
    f.input.modifiers = ModifiersState::SHIFT;
    f.key(KeyCode::Tab, None);
    assert_eq!(f.state.canvas_controls.focus.as_deref(), Some("CompMenu_UiShadow"));
    f.input.modifiers = ModifiersState::empty();
    f.key(KeyCode::Tab, None);
    f.key(KeyCode::Enter, None);
    assert_eq!(f.state.open_menu, OpenMenu::ColorPicker);
    let tree = f.form();
    for id in ["CgeColorChannel0", "CgeColorChannel1", "CgeColorChannel2", "CgeColorChannel3", "CgeColorApply", "CgeColorCancel", "Slider_ColorA"] {
        let [x, y] = center(&tree, id);
        let rect = find_rect(&tree, id).unwrap();
        assert!(rect.width >= 20.0 && rect.height >= 20.0 && rect.x >= 0.0 && rect.x + rect.width <= 880.0, "{id} {rect:?}");
        if id.starts_with("CgeColorChannel") { assert!(rect.width >= 64.0); }
        assert_eq!(hover_name(&tree, x, y), id);
    }
    assert_eq!(node(&tree, "Slider_ColorA::fill").style.corner_radius, 0.0);
    f.key(KeyCode::Escape, None);
    assert_eq!(f.state.open_menu, OpenMenu::None);
    assert_eq!(f.state.canvas_controls.focus.as_deref(), Some("OpenColor_UiShadow"));
    f.command("Fold_UiShadow");
    assert!(find_rect(&f.form(), "CgeOffsetX").is_none());
}

#[test]
fn cge_editor_invalid_drafts_color_and_undo() {
    let mut f = Fixture::new();
    f.command("Add2D_Shadow");
    f.command("Add2D_Outline");
    f.state.scene_dirty = false;
    f.command("CgeOffsetX");
    f.key(KeyCode::Digit1, Some("8"));
    f.key(KeyCode::End, None);
    f.key(KeyCode::Digit1, Some("3"));
    assert_eq!(f.shadow().offset, [2.0, 2.0]);
    assert!(!f.state.scene_dirty);
    let restore = apply_preview(&f.state, &mut f.app.world).unwrap();
    assert_eq!(f.shadow().offset, [8.0, 2.0]);
    restore.restore(&mut f.app.world);
    f.key(KeyCode::Enter, None);
    f.key(KeyCode::Tab, None);
    let tree = f.form();
    assert_eq!(node(&tree, "CgeOffsetX").style.border_color, crate::theme_ext::pk::ERR);
    assert_eq!(f.history(), (2, 0));
    f.key(KeyCode::Escape, None);
    for (field, invalid) in [("CgeOffsetX", "NaN"), ("CgeOffsetX", "33"), ("CgeWidth", "-1"), ("CgeWidth", "17")] {
        f.value(field, invalid);
        assert!(f.state.graphic_effects.draft.as_ref().unwrap().invalid());
        f.key(KeyCode::Escape, None);
    }
    f.value("CgeOffsetY", "-0.0");
    assert_eq!(f.shadow().offset[1].to_bits(), 0);
    f.value("CgeOffsetY", "-0.0");
    assert_eq!(f.history(), (3, 0));

    f.command("OpenColor_UiShadow");
    let tree = f.form();
    f.click(&tree, "CgeColorChannel0", MouseButton::Left);
    f.key(KeyCode::Digit1, Some("1.01"));
    assert_eq!(crate::color_picker::current_color(&f.app, &f.state)[0], 0.0);
    f.command("CgeColorApply");
    assert_eq!(f.history(), (3, 0));
    f.key(KeyCode::Escape, None);
    f.command("OpenColor_UiShadow");
    crate::color_picker::apply_color(&mut f.app, &mut f.state, [1.0, 0.0, 0.0, 0.4]);
    assert_eq!(f.shadow().color, UiShadow::default().color);
    f.command("CgeColorApply");
    assert_eq!(f.shadow().color, [1.0, 0.0, 0.0, 0.4]);
    assert_eq!(f.history(), (4, 0));

    f.app.world.get_mut::<UiShadow>(f.entity).unwrap().offset[0] = f32::NAN;
    let tree = f.form();
    assert_eq!(node(&tree, "CgeOffsetX").style.border_color, crate::theme_ext::pk::ERR);
    assert!(!f.shadow().is_valid());
    f.command("CompMenu_UiShadow");
    f.command("CompCtx_Reset");
    assert!(f.shadow().is_valid());
    f.state.undo(&mut f.app).unwrap();
    assert!(f.shadow().offset[0].is_nan());
}

#[test]
fn cge_editor_drag_abort_selection_blur_and_play() {
    let mut f = Fixture::new();
    f.command("Add2D_Shadow");
    f.state.scene_dirty = false;
    let tree = f.form();
    f.state.insp_scroll = (find_rect(&tree, "Fold_UiShadow").unwrap().y - 160.0).max(0.0);
    let tree = f.form();
    let p = center(&tree, "CgeOffsetX");
    let end = [p[0] + 60.0, p[1]];
    f.mouse(&tree, p, MouseButton::Left, ElementState::Pressed);
    f.input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut f.state, &mut f.app);
    assert_eq!(f.history(), (1, 0));
    let restore = apply_preview(&f.state, &mut f.app.world).unwrap();
    assert_eq!(f.shadow().offset, [8.0, 2.0]);
    restore.restore(&mut f.app.world);
    f.mouse(&tree, end, MouseButton::Left, ElementState::Released);
    assert_eq!(f.history(), (2, 0));
    assert_eq!(f.shadow().offset, [8.0, 2.0]);
    f.state.undo(&mut f.app).unwrap();
    assert_eq!(f.shadow().offset, [2.0, 2.0]);
    f.state.redo(&mut f.app).unwrap();
    f.state.scene_dirty = false;

    for by in 0..4 {
        f.mouse(&tree, p, MouseButton::Left, ElementState::Pressed);
        f.input.handle_cursor_moved(end[0], end[1], Some(&tree), &mut f.state, &mut f.app);
        match by {
            0 => f.key(KeyCode::Escape, None),
            1 => f.input.handle_window_focus_lost(&mut f.state, &mut f.app),
            2 => f.input.handle_window_cursor_left(&mut f.state, &mut f.app),
            _ => f.state.select_entity(Some(f.canvas), &f.app),
        }
        f.mouse(&tree, end, MouseButton::Left, ElementState::Released);
        assert!(f.state.graphic_effects.draft.is_none());
        assert_eq!(f.shadow().offset, [8.0, 2.0]);
        assert_eq!(f.history(), (2, 0));
        assert!(!f.state.scene_dirty);
    }

    f.state.select_entity(Some(f.entity), &f.app);
    f.command("CgeOffsetX");
    f.key(KeyCode::Digit1, Some("12"));
    f.state.enter_play_mode(&mut f.app);
    assert!(f.state.is_playing);
    assert_eq!(f.shadow().offset, [8.0, 2.0]);
    f.command("UiShadowEnabled");
    assert!(f.shadow().enabled);
    f.state.exit_play_mode(&mut f.app);
    f.entity = f.state.selected.unwrap();
    assert_eq!(f.shadow().offset, [8.0, 2.0]);
    assert_eq!(f.history(), (2, 0));
    assert!(!f.state.scene_dirty);
}

#[test]
fn cge_editor_scene_guide_does_not_enter_game() {
    let mut f = Fixture::new();
    f.command("Add2D_Shadow");
    f.command("Add2D_Outline");
    f.app.tick_edit_only();
    f.state.show_gizmos = true;
    let count = |f: &mut Fixture, scene: bool| {
        let mut tree = UiTree::new();
        let root = if scene { crate::viewport_tabs::build_scene_pane(&mut tree, &mut f.app, &f.state, 500.0, 400.0) }
            else { crate::viewport_tabs::build_game_pane(&mut tree, &mut f.app, &f.state, 500.0, 400.0) };
        tree.set_root(root);
        tree.compute_layout(500.0, 400.0);
        tree.iter().filter(|(_, node)| node.name.starts_with("scene_view::cge::")).count()
    };
    assert!(count(&mut f, true) > 0);
    assert_eq!(count(&mut f, false), 0);
    f.state.show_gizmos = false;
    assert_eq!(count(&mut f, true), 0);
    f.state.show_gizmos = true;
    f.state.is_playing = true;
    assert_eq!(count(&mut f, true), 0);
    f.state.is_playing = false;
    f.state.select_entity(Some(f.canvas), &f.app);
    assert_eq!(count(&mut f, true), 0);
}

#[test]
fn cge_editor_prefab_pair_tracks_and_reverts_grouped_fields() {
    let mut f = Fixture::new();
    f.command("Add2D_Shadow");
    f.command("Add2D_Outline");
    let scene = me_scene::capture_scene_document(&mut f.app.world, "CGE");
    let root_id = me_scene::scene_record_id(&f.app.world, f.canvas).unwrap();
    let node_id = me_scene::scene_record_id(&f.app.world, f.entity).unwrap();
    let entities = [root_id, node_id].map(|id| scene.entities.iter().find(|record| record.stable_id == id).unwrap().clone());
    let prefab = PrefabAsset { schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "CGE".into(), entities: entities.to_vec() };
    let source = PrefabSourceRef { guid: Some(me_base::AssetGuid::from_hash(b"cge-test")), path: "assets/CGE.prefab.ron".into() };
    let left = me_scene::instantiate_linked_prefab(&mut f.app.world, &prefab, source.clone(), me_base::Vec3::ZERO).unwrap()[1];
    let right = me_scene::instantiate_linked_prefab(&mut f.app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[1];
    f.entity = left;
    f.state.select_entity(Some(left), &f.app);
    f.value("CgeOffsetX", "9");
    f.value("CgeOffsetY", "10");
    let keys = |f: &Fixture, entity| f.app.world.get::<PrefabInstanceNode>(entity).unwrap().overridden_fields.clone();
    assert_eq!(keys(&f, left).into_iter().collect::<Vec<_>>(), ["ui_shadow.offset"]);
    assert!(keys(&f, right).is_empty());
    f.command("OpenColor_UiOutline");
    crate::color_picker::apply_color(&mut f.app, &mut f.state, [0.0, 0.4, 0.5, 0.6]);
    f.command("CgeColorApply");
    f.state.prefab_ui.owner = Some(left);
    assert!(crate::inspector_panel::prefab::prefab_ops::click("RevertField_ui_shadow.offset", &mut f.state, &mut f.app));
    assert_eq!(f.shadow().offset, [2.0, 2.0]);
    assert_eq!(keys(&f, left).into_iter().collect::<Vec<_>>(), ["ui_outline.color"]);
    f.state.undo(&mut f.app).unwrap();
    assert_eq!(f.shadow().offset, [9.0, 10.0]);
    assert!(keys(&f, left).contains("ui_shadow.offset"));
    assert_eq!(f.app.world.get::<UiShadow>(right).unwrap().offset, [2.0, 2.0]);
    f.command("CompMenu_UiShadow");
    f.state.prefab_ui.owner = Some(left);
    assert!(crate::inspector_panel::prefab::prefab_ops::click("CompCtx_RevertComp", &mut f.state, &mut f.app));
    assert_eq!(f.shadow(), UiShadow::default());
    assert_eq!(keys(&f, left).into_iter().collect::<Vec<_>>(), ["ui_outline.color"]);
}
