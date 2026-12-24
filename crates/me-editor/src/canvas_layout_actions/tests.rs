use super::*;
use crate::controls::{EditorInputController, hover_name};
use crate::keyboard::EditorKeyInput;
use crate::state::EditorLayout;
use crate::theme_ext::pk;
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_scene::{SceneName, UiImage};
use me_ui::{UiRect, UiTree, WidgetKind};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState};

#[path = "tests/content_fit.rs"]
mod content_fit;
#[path = "tests/aspect.rs"]
mod aspect_authoring;
#[path = "tests/layout_properties.rs"]
mod layout_properties;

#[path = "tests/layout_commands.rs"]
mod layout_commands;

struct Editor {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    size: [f32; 2],
}

impl Editor {
    fn new(size: [f32; 2]) -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, controls: EditorInputController::default(), size }
    }

    fn tree(&mut self) -> UiTree {
        build_editor_ui_tree(&crate::theme_ext::build_ide_theme(), &mut self.app, &self.state, self.size[0], self.size[1])
    }

    fn click(&mut self, name: &str) {
        let mut tree = self.tree();
        let mut rect = find_rect(&tree, name).unwrap_or_else(|| panic!("missing {name}"));
        if let Some(body) = find_rect(&tree, "InspectorBody")
            && tree.iter().find(|(_, node)| node.name == name).is_some_and(|(mut id, _)| {
                while let Some(parent) = tree.get(id).and_then(|n| n.parent) {
                    if tree.get(parent).unwrap().name == "InspectorContent" { return true; }
                    id = parent;
                }
                false
            }) {
            let y = rect.y + rect.height * 0.5;
            if y < body.y + 4.0 || y > body.y + body.height - 4.0 {
                self.state.insp_scroll = (self.state.insp_scroll + y - body.y - body.height * 0.5).max(0.0);
                tree = self.tree();
                rect = find_rect(&tree, name).unwrap();
            }
        }
        let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
        assert_eq!(hover_name(&tree, x, y), name, "center of {name} at {rect:?}");
        self.controls.handle_cursor_moved(x, y, Some(&tree), &mut self.state, &mut self.app);
        for action in [ElementState::Pressed, ElementState::Released] {
            self.controls.handle_mouse_button(MouseButton::Left, action, &tree, &mut self.state, &mut self.app, None);
        }
    }

    fn key(&mut self, code: KeyCode, modifiers: ModifiersState) {
        self.controls.modifiers = modifiers;
        self.controls.route_key(EditorKeyInput { code: Some(code), pressed: true, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        self.controls.modifiers = ModifiersState::default();
    }

    fn input(&mut self, field: &str, text: &str) {
        self.click(&format!("CanvasEdit_{field}"));
        self.controls.handle_ime_commit(text, &mut self.state);
        self.key(KeyCode::Enter, ModifiersState::default());
    }

    fn create(&mut self, entry: &str) -> Entity {
        self.click("Menu_GameObject");
        self.click("MenuSub_go-ui");
        self.click(entry);
        self.state.selected.unwrap()
    }

    fn pick_kind(&mut self, index: usize) {
        self.click("LayoutKindPickBtn");
        self.click(&format!("CanvasPick_LayoutKindPickBtn_{index}"));
    }

    fn group(&self, e: Entity) -> UiLayoutGroup { *self.app.world.get(e).unwrap() }

    fn rect(&self, e: Entity) -> RectTransform { *self.app.world.get(e).unwrap() }

    fn selection(&mut self, e: Entity) { self.state.select_entity(Some(e), &self.app); }

    fn frame(&self) -> &CanvasFrame { frame(&self.app.world).unwrap() }
}

fn style(tree: &UiTree, name: &str) -> (WidgetKind, [f32; 4]) {
    let (_, n) = tree.iter().find(|(_, n)| n.name == name).unwrap_or_else(|| panic!("missing {name}"));
    (n.kind.clone(), n.style.border_color)
}

#[test]
fn canvas_layout_editor_menus_and_kind_drafts() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let group = editor.create("CreateUiVBoxBtn");
    let canvas = editor.app.world.get::<ParentEntity>(group).unwrap().0;
    assert!(editor.app.world.get::<UiCanvas>(canvas).is_some());
    assert_eq!(editor.app.world.get::<SceneName>(group).unwrap().0, "Vertical Group");
    assert!(!editor.app.world.get::<UiImage>(group).unwrap().raycast_target);
    assert_eq!(editor.rect(group), crate::canvas_ops::stretch_rect());
    editor.input("LayoutPadLeft", "10");
    editor.input("LayoutSpacing", "8");
    editor.click("LayoutAlign_4");
    editor.click("LayoutCtrlWidthToggle");
    let vertical = editor.group(group);
    editor.pick_kind(0);
    assert!(matches!((vertical.kind, editor.group(group).kind), (LayoutGroupKind::Vertical(v), LayoutGroupKind::Horizontal(h)) if v == h));
    editor.pick_kind(2);
    let grid = editor.group(group);
    assert_eq!((grid.padding, grid.child_alignment), (vertical.padding, LayoutAlignment::MiddleCenter));
    assert!(matches!(grid.kind, LayoutGroupKind::Grid(grid) if grid.spacing == [8.0; 2]));
    editor.input("LayoutCellX", "120");
    editor.click("LayoutConstraintPickBtn");
    editor.click("CanvasPick_LayoutConstraintPickBtn_1");
    editor.input("LayoutConstraintCount", "0");
    let grid = editor.group(group);
    assert!(matches!(grid.kind, LayoutGroupKind::Grid(grid) if grid.cell_size[0] == 120.0 && grid.constraint == GridConstraint::FixedColumnCount(1)));
    editor.click("OpenAddCompBtn");
    editor.click("MenuSub_comp-layout");
    editor.click("Add2D_LayoutVertical");
    assert_eq!(editor.group(group), vertical);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.group(group), grid);
    editor.key(KeyCode::KeyY, ModifiersState::CONTROL);
    assert_eq!(editor.group(group), vertical);
    editor.pick_kind(2);
    assert_eq!(editor.group(group), grid);

    let nested = editor.create("CreateUiHBoxBtn");
    assert_eq!(editor.app.world.get::<ParentEntity>(nested).unwrap().0, group);
    assert_eq!(editor.rect(nested).size_delta, [200.0, 120.0]);
    let grid = editor.create("CreateUiGridBtn");
    assert!(matches!(editor.group(grid).kind, LayoutGroupKind::Grid(_)));
}

#[test]
fn anchor_presets_preserve_nested_corners_across_point_and_stretch_anchors() {
    let mut editor = Editor::new([1024.0, 720.0]);
    let parent = editor.create("CreateUiImageBtn");
    let child = editor.create("CreateUiImageBtn");
    assert_eq!(editor.app.world.get::<ParentEntity>(child).unwrap().0, parent);
    let original = RectTransform {
        pivot: [0.25, 0.75], anchored_position: [32.0, -24.0],
        size_delta: [96.0, 80.0], rotation_degrees: -20.0, ..Default::default()
    };
    editor.app.world.entity_mut(parent).insert(RectTransform {
        pivot: [0.75, 0.25], size_delta: [300.0, 200.0], rotation_degrees: 30.0, ..Default::default()
    });
    editor.app.world.entity_mut(child).insert(original);
    editor.state.sync_after_scene_edit(&mut editor.app);

    let corners = |editor: &Editor| {
        let node = editor.frame().node(child).unwrap();
        crate::rect_tool_projection::corners(node.local_rect)
            .map(|point| node.plane_from_local.transform_point2(point.into()))
    };
    let initial_corners = corners(&editor);
    for (id, min, max, size) in [
        (0, [0.0, 1.0], [0.0, 1.0], [96.0, 80.0]),
        (8, [0.0; 2], [1.0; 2], [-204.0, -120.0]),
        (10, [1.0, 0.5], [1.0, 0.5], [96.0, 80.0]),
        (14, [0.5, 0.0], [0.5, 1.0], [96.0, -120.0]),
        (12, [0.0; 2], [1.0, 0.0], [-204.0, 80.0]),
    ] {
        editor.click("RectAnchorPresetBtn");
        editor.click(&format!("CanvasPick_RectAnchorPresetBtn_{id}"));
        let rect = editor.rect(child);
        assert_eq!((rect.anchor_min, rect.anchor_max), (min, max));
        for (actual, expected) in rect.size_delta.into_iter().zip(size) {
            assert!((actual - expected).abs() < 0.001, "preset {id}: size delta {actual} != {expected}");
        }
        assert_eq!((rect.pivot, rect.rotation_degrees), (original.pivot, original.rotation_degrees));
        for (initial, current) in initial_corners.into_iter().zip(corners(&editor)) {
            assert!(initial.distance(current) < 0.001, "preset {id} moved a corner from {initial:?} to {current:?}");
        }
    }

    for _ in 0..5 { assert!(editor.state.undo(&mut editor.app).is_some()); }
    assert_eq!(editor.rect(child), original);
}

#[test]
fn canvas_layout_editor_driven_axes_and_atomic_bake() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let group = editor.create("CreateUiHBoxBtn");
    let first = editor.create("CreateUiImageBtn");
    editor.selection(group);
    let second = editor.create("CreateUiImageBtn");
    let initial = RectTransform {
        anchor_min: [0.25, 0.33], anchor_max: [0.5, 0.33], pivot: [0.25, 0.75], size_delta: [100.0, 60.0],
        anchored_position: [18.0, 27.0], rotation_degrees: 45.0,
    };
    editor.app.world.entity_mut(first).insert(initial);
    editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 640.0, height: 360.0 });
    editor.selection(first);
    let tree = editor.tree();
    assert!(matches!(style(&tree, "CanvasEdit_RectWidth"), (WidgetKind::Panel, pk::WARN)));
    assert!(matches!(style(&tree, "CanvasEdit_RectHeight").0, WidgetKind::Panel));
    assert!(matches!(style(&tree, "CanvasEdit_PivotX").0, WidgetKind::Button { .. }));
    editor.click("RectEditPrefSizeBtn");
    assert_eq!(editor.state.numeric_field.as_deref(), Some("LayoutPrefW"));
    assert_eq!(editor.app.world.get::<UiLayoutElement>(first).unwrap().preferred_width, Some(100.0));
    editor.key(KeyCode::Escape, ModifiersState::default());
    editor.click("LayoutElemPrefWToggle");
    assert!(matches!(style(&editor.tree(), "CanvasEdit_LayoutPrefW").0, WidgetKind::Panel));
    editor.click("LayoutElemPrefWToggle");
    editor.input("LayoutPrefW", "abc");
    assert_eq!(style(&editor.tree(), "CanvasEdit_LayoutPrefW").1, pk::ERR);
    assert_eq!(editor.app.world.get::<UiLayoutElement>(first).unwrap().preferred_width, Some(100.0));
    editor.key(KeyCode::Escape, ModifiersState::default());
    editor.input("LayoutPrefW", "-1");
    assert_eq!(editor.app.world.get::<UiLayoutElement>(first).unwrap().preferred_width, Some(0.0));
    assert!(find_rect(&editor.tree(), "LayoutClampHint").is_some());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    editor.click("LayoutElemIgnoreToggle");
    assert!(editor.frame().layout_slot(first).is_none());
    assert_eq!(editor.rect(first), initial);
    assert!(matches!(style(&editor.tree(), "CanvasEdit_RectLeft").0, WidgetKind::Button { .. }));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    editor.click("LayoutMoveNextBtn");
    assert_eq!(editor.frame().layout_driver(first).unwrap().slot_index, 1);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.frame().layout_driver(first).unwrap().slot_index, 0);
    editor.click("RectSelectLayoutParentBtn");
    assert_eq!(editor.state.selected, Some(group));
    editor.click("LayoutCtrlWidthToggle");
    editor.selection(first);
    let expected = editor.frame().layout_slot(first).unwrap().size().x;
    editor.click("RectConvertPointAnchorBtn");
    let fixed = editor.rect(first);
    assert_eq!((fixed.anchor_min[0], fixed.anchor_max[0], fixed.size_delta[0]), (0.5, 0.5, expected));
    assert!(matches!(style(&editor.tree(), "CanvasEdit_RectWidth").0, WidgetKind::Button { .. }));
    editor.input("RectWidth", "120");
    assert_eq!(editor.rect(first).size_delta[0], 120.0);
    assert_eq!(editor.rect(first).anchored_position, initial.anchored_position);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert_eq!(editor.rect(first), initial);

    editor.selection(group);
    editor.click("LayoutGroupEnableToggle");
    assert_eq!(editor.rect(first), initial);
    assert!(editor.frame().layout_slot(first).is_none());
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    editor.click(GROUP_MENU);
    editor.click("LayoutMenu_Remove");
    assert!(editor.app.world.get::<UiLayoutGroup>(group).is_none());
    assert_eq!(editor.rect(first), initial);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);

    let second_initial = editor.rect(second);
    let geometry = [first, second].map(|e| editor.frame().node(e).unwrap().target_rect);
    editor.state.locked_entities.insert(second.to_bits());
    assert!(!commands::can_bake(&editor.state, &editor.app, group));
    handle_command("LayoutMenu_BakeToRects", &mut editor.state, &mut editor.app, group);
    assert!(editor.group(group).enabled);
    assert_eq!([editor.rect(first), editor.rect(second)], [initial, second_initial]);
    editor.state.locked_entities.clear();
    editor.click(GROUP_MENU);
    editor.click("LayoutMenu_BakeToRects");
    assert!(!editor.group(group).enabled);
    assert_eq!([first, second].map(|e| editor.frame().node(e).unwrap().target_rect), geometry);
    assert_ne!(editor.rect(first), initial);
    assert_eq!(editor.rect(first).rotation_degrees, initial.rotation_degrees);
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    assert!(editor.group(group).enabled);
    assert_eq!([editor.rect(first), editor.rect(second)], [initial, second_initial]);
}

#[test]
fn canvas_layout_editor_200px_controls_and_wrap() {
    let mut editor = Editor::new([880.0, 640.0]);
    let group = editor.create("CreateUiHBoxBtn");
    editor.app.world.entity_mut(group).insert(SceneName("AReallyLongContainerNameWithoutAnyWordBreaksAtAll".into()));
    let child = editor.create("CreateUiImageBtn");
    let root = |tree: &mut UiTree| {
        let root = tree.spawn("TestInspector", WidgetKind::Panel, me_ui::UiStyle { width: Some(200.0), ..Default::default() });
        tree.set_root(root);
        root
    };
    let mut container = UiTree::new();
    let panel = root(&mut container);
    crate::canvas_layout_ui::build(&mut container, &editor.app, &editor.state, panel, group);
    container.compute_layout(200.0, 640.0);
    for field in ["LayoutPadLeft", "LayoutPadRight", "LayoutPadTop", "LayoutPadBottom"] {
        assert!(find_rect(&container, &format!("CanvasEdit_{field}")).unwrap().width >= 78.0);
    }
    assert!(find_rect(&container, "LayoutReverseHint::line_1").is_some());
    for i in 0..9 { assert_eq!(find_rect(&container, &format!("LayoutAlign_{i}")).unwrap().width, 20.0); }
    let mut driven = UiTree::new();
    let panel = root(&mut driven);
    let rect = editor.rect(child);
    crate::inspector_2d::build(&mut driven, &editor.app, &editor.state, panel, child);
    driven.compute_layout(200.0, 640.0);
    assert!(find_rect(&driven, "RectDrivenBanner::line_1").is_some());
    assert!(find_rect(&driven, "RectAuthoredSummary").is_some());
    assert_eq!(editor.rect(child), rect);
    editor.app.world.entity_mut(group).insert(UiLayoutGroup { kind: LayoutGroupKind::Grid(GridLayout { constraint: GridConstraint::FixedColumnCount(2), ..Default::default() }), ..Default::default() });
    editor.app.world.entity_mut(child).insert(UiLayoutElement { flexible_width: Some(1.0), ..Default::default() });
    let mut grid = UiTree::new();
    let panel = root(&mut grid);
    crate::canvas_layout_ui::build(&mut grid, &editor.app, &editor.state, panel, group);
    grid.compute_layout(200.0, 640.0);
    assert!(find_rect(&grid, "CanvasEdit_LayoutConstraintCount").is_some());
    let mut element = UiTree::new();
    let panel = root(&mut element);
    crate::canvas_layout_ui::build(&mut element, &editor.app, &editor.state, panel, child);
    element.compute_layout(200.0, 640.0);
    assert!(find_rect(&element, "LayoutGridIgnoreHint::line_1").is_some());
    for tree in [&container, &driven, &grid, &element] {
        for (_, node) in tree.iter() {
            let rect = node.computed_rect;
            assert!(rect.x + rect.width <= 200.5, "{} overflows 200 px: {rect:?}", node.name);
        }
    }
}

#[test]
fn canvas_layout_editor_reverse_changes_slots_and_sibling_actions_change_hit_order() {
    let mut editor = Editor::new([1600.0, 900.0]);
    let group = editor.create("CreateUiHBoxBtn");
    let root = editor.app.world.get::<ParentEntity>(group).unwrap().0;
    editor.app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    let first = editor.create("CreateUiImageBtn");
    editor.selection(group);
    let second = editor.create("CreateUiImageBtn");
    editor.app.world.entity_mut(root).insert(me_scene::CanvasScaler { scale_mode: me_scene::CanvasScaleMode::ConstantPixelSize, ..Default::default() });
    for item in [first, second] {
        editor.app.world.entity_mut(item).insert(RectTransform { size_delta: [60.0; 2], rotation_degrees: 45.0, ..Default::default() });
    }
    editor.state.sync_game_slot(&mut editor.app, UiRect { x: 0.0, y: 0.0, width: 640.0, height: 360.0 });
    let hit = |editor: &Editor| {
        let frame = editor.frame();
        let point = frame.view().unwrap().viewport.target_to_window([60.0, 30.0]).unwrap();
        frame.hit_test_detail(point).map(|h| h.entity)
    };
    assert_eq!(editor.frame().view().unwrap().viewport.target_size, [640, 360]);
    let x = |editor: &Editor| [first, second].map(|entity| editor.frame().project_local(entity, [0.0; 2]).unwrap()[0].round() as i32);
    let order = |editor: &Editor| editor.frame().nodes.iter().filter_map(|node| [first, second].contains(&node.entity).then_some(node.entity)).collect::<Vec<_>>();
    assert_eq!((x(&editor), hit(&editor), order(&editor)), ([30, 90], Some(second), vec![first, second]));
    editor.selection(group);
    editor.click("LayoutReverseToggle");
    assert_eq!((x(&editor), hit(&editor), order(&editor)), ([90, 30], Some(second), vec![first, second]));
    editor.selection(first);
    editor.click("LayoutMoveNextBtn");
    assert_eq!((x(&editor), hit(&editor), order(&editor)), ([30, 90], Some(first), vec![second, first]));
    editor.key(KeyCode::KeyZ, ModifiersState::CONTROL);
    editor.click(&format!("EntityRow_{}", first.to_bits()));
    editor.key(KeyCode::ArrowDown, ModifiersState::ALT);
    assert_eq!(hit(&editor), Some(first));
}
