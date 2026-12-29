use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::hover_name;
use crate::theme_ext::{build_ide_theme, pk};
use crate::workspace::{build_editor_ui_tree, find_rect};
use me_ecs::LocalTransform;
use me_scene::{SiblingIndex, TransactionLog, UiImage};
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

struct Editor { app: App, state: EditorState, input: EditorInputController }

impl Editor {
    fn new() -> Self {
        let mut app = crate::build_editor_app(true);
        let mut state = EditorState::default();
        state.apply_layout(crate::state::EditorLayout::Default);
        state.new_2d_scene(&mut app);
        Self { app, state, input: EditorInputController::default() }
    }

    fn canvas(&mut self, name: &str) -> Entity {
        self.app.world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, crate::canvas_ops::stretch_rect(), UiCanvas::default())).id()
    }

    fn button(&mut self, canvas: Entity, name: &str, order: u32, pos: [f32; 2]) -> Entity {
        let rect = RectTransform { anchored_position: pos, size_delta: [100.0, 36.0], ..Default::default() };
        self.app.world.spawn((SceneName(name.into()), LocalTransform::IDENTITY, ParentEntity(canvas), SiblingIndex(order), rect, UiImage::default(), UiButton::default())).id()
    }

    fn select(&mut self, owner: Entity) { self.state.select_entity(Some(owner), &self.app); }
    fn tx(&self) -> usize { self.app.world.resource::<TransactionLog>().undo_len() }
    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None), "{id}");
    }

    fn cursor(&mut self, tree: &UiTree, [x, y]: [f32; 2]) { self.input.handle_cursor_moved(x, y, Some(tree), &mut self.state, &mut self.app); }
    fn mouse(&mut self, tree: &UiTree, button: MouseButton, edge: ElementState) {
        self.input.handle_mouse_button(button, edge, tree, &mut self.state, &mut self.app, None);
    }

    fn ui(&mut self, w: f32, h: f32) -> UiTree { build_editor_ui_tree(&build_ide_theme(), &mut self.app, &self.state, w, h) }

    fn inspector(&self, width: f32) -> UiTree {
        let mut tree = UiTree::new();
        let root = crate::inspector_panel::build_inspector(&mut tree, &self.app, &self.state, width, 1600.0);
        tree.set_root(root);
        tree.compute_layout(width, 1600.0);
        tree
    }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { find_rect(tree, id).unwrap_or_else(|| panic!("missing widget {id}")) }
fn center(rect: UiRect) -> [f32; 2] { [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5] }
fn hit(tree: &UiTree, id: &str) {
    let [x, y] = center(rect(tree, id));
    assert_eq!(hover_name(tree, x, y), id, "{} @ {:?}", id, rect(tree, id));
}
fn caption(tree: &UiTree, id: &str) -> String {
    tree.iter().filter(|(_, node)| node.name.starts_with(id)).filter_map(|(_, node)| match &node.kind {
        me_ui::WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ")
}

#[test]
fn canvas_nav_fields_preserve_hidden_values_and_focused_color_undo() {
    let mut editor = Editor::new();
    let canvas = editor.canvas("Canvas");
    let button = editor.button(canvas, "Source", 0, [0.0; 2]);
    editor.select(button);
    let tree = editor.inspector(200.0);
    hit(&tree, "UiNavCustomizeBtn");
    let colors = ["OpenColor_BtnNormal", "OpenColor_BtnHover", "OpenColor_BtnPress", "OpenColor_BtnFocus", "OpenColor_BtnDisabled"];
    for pair in colors.windows(2) {
        let (a, b) = (rect(&tree, pair[0]), rect(&tree, pair[1]));
        assert!(a.y + a.height <= b.y);
    }

    editor.command("OpenColor_BtnFocus");
    let before = editor.tx();
    let original = [0.88, 0.94, 1.0, 1.0];
    assert_eq!(editor.app.world.get::<UiButton>(button).unwrap().focused_color, original);
    crate::color_picker::begin_input_color_drag(&editor.app, &mut editor.state);
    for color in [[0.25; 4], [0.5; 4]] { crate::color_picker::apply_color(&mut editor.app, &mut editor.state, color); }
    assert_eq!(crate::color_picker::current_color(&editor.app, &editor.state), [0.5; 4]);
    assert_eq!(editor.app.world.get::<UiButton>(button).unwrap().focused_color, original);
    assert_eq!(editor.tx(), before);
    crate::color_picker::finish_input_color_drag(&mut editor.app, &mut editor.state, true);
    assert_eq!(editor.tx(), before + 1);
    assert_eq!(editor.state.undo(&mut editor.app).as_deref(), Some("Edit Button Focused Color"));
    assert_eq!(editor.app.world.get::<UiButton>(button).unwrap().focused_color, original);

    editor.command("UiBtnActionPickBtn");
    editor.command("CanvasPick_UiBtnActionPickBtn_5");
    let tree = editor.inspector(200.0);
    let view = rect(&tree, "InspectorBody");
    let toggle = rect(&tree, "UiBtnActionInteractableToggle");
    editor.state.insp_scroll += (toggle.y + toggle.height - view.y - view.height).max(0.0);
    let tree = editor.inspector(200.0);
    hit(&tree, "CanvasEdit_ActionTarget");
    hit(&tree, "UiBtnActionInteractableToggle");
    editor.command("CanvasEdit_ActionTarget");
    editor.state.numeric_draft = "Source".into();
    crate::inspector_2d_actions::commit_field(&mut editor.state, &mut editor.app);
    editor.command("UiBtnActionInteractableToggle");
    assert_eq!(editor.app.world.get::<UiButton>(button).unwrap().on_click,
        me_scene::ButtonClickBinding::SetButtonInteractable { target_name: "Source".into(), interactable: true });

    editor.command("UiNavCustomizeBtn");
    let target = editor.button(canvas, "Target", 1, [140.0, 0.0]);
    editor.command("CanvasPick_UiNavModePickBtn_1");
    editor.command("UiNavWrapToggle");
    editor.command("CanvasPick_UiNavModePickBtn_3");
    editor.command(&format!("CanvasPick_UiNavRightPickBtn_{}", target.to_bits()));
    for (value, wrap, slot) in [(0, false, false), (1, true, false), (2, true, false), (4, false, false), (3, false, true)] {
        editor.command(&format!("CanvasPick_UiNavModePickBtn_{value}"));
        let tree = editor.inspector(200.0);
        assert_eq!(find_rect(&tree, "UiNavWrapToggle").is_some(), wrap);
        assert_eq!(find_rect(&tree, "UiNavRightPickBtn").is_some(), slot);
        assert_eq!(find_rect(&tree, "UiNavVisualizeToggle").is_some(), value != 4);
        let nav = editor.app.world.get::<UiNavigation>(button).unwrap();
        assert!(nav.wrap_around);
        assert_eq!(nav.select_on_right.resolve(&editor.app.world), Some(target));
    }
    editor.command("CompMenu_UiNavigation");
    assert_eq!(editor.state.open_menu, OpenMenu::CanvasPicker);
    editor.command("UiNavResetBtn");
    assert_eq!(*editor.app.world.get::<UiNavigation>(button).unwrap(), UiNavigation::default());
    editor.command("UiNavRemoveBtn");
    assert!(editor.app.world.get::<UiNavigation>(button).is_none());
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get::<UiNavigation>(button).is_some());

    let empty = editor.app.world.spawn(LocalTransform::IDENTITY).id();
    editor.select(empty);
    editor.command("Add2D_Navigation");
    assert!(editor.app.world.get::<RectTransform>(empty).is_some());
    editor.state.undo(&mut editor.app).unwrap();
    assert!(editor.app.world.get::<RectTransform>(empty).is_none() && editor.app.world.get::<UiNavigation>(empty).is_none());
}

#[test]
fn canvas_nav_three_pick_channels_and_narrow_geometry() {
    let mut editor = Editor::new();
    let canvas = editor.canvas("Canvas");
    let other = editor.canvas("Other Canvas");
    let source = editor.button(canvas, "Source", 0, [-150.0, 0.0]);
    let target = editor.button(canvas, "Very long control name with a distinct ending", 1, [140.0, 0.0]);
    let cross = editor.button(other, "Cross Canvas", 0, [0.0, -130.0]);
    editor.app.world.entity_mut(source).insert(UiNavigation { mode: Mode::Explicit, ..Default::default() });
    for i in 0..16 { editor.button(other, &format!("Page Item {i}"), 1 + i, [200.0 + i as f32 * 105.0, 110.0]); }
    editor.app.tick_edit_only();
    editor.select(source);
    let menu = |editor: &Editor, id: &str| picker_entries(&editor.state, &editor.app, id).unwrap().into_iter().filter_map(|entry| {
        if let MenuEntry::Item { id, label, .. } = entry { Some((id, label)) } else { None }
    }).collect::<Vec<_>>();
    let entries = menu(&editor, "UiNavRightPickBtn");
    assert_eq!(entries.len(), 18);
    assert_eq!(entries[0].0, "CanvasPick_UiNavRightPickBtn_none");
    assert!(entries.iter().any(|(_, label)| label.contains("Cross Canvas") && label.ends_with("Button · Ready")));
    assert!(!entries.iter().any(|(_, label)| label.contains("Source")));
    assert!(entries.iter().any(|(id, _)| id == "CanvasPickerNext"));
    editor.command("UiNavRightPickBtn");
    editor.command("CanvasPickerNext");
    let entries = menu(&editor, "UiNavRightPickBtn");
    assert_eq!(entries.len(), 4);
    assert!(entries.iter().any(|(id, _)| id == "CanvasPickerPrevious"));
    editor.state.close_menus();

    editor.select(canvas);
    assert_eq!(menu(&editor, FIRST).len(), 3);
    editor.command(&format!("CanvasPick_{FIRST}_{}", target.to_bits()));
    assert_eq!(editor.app.world.get::<UiCanvas>(canvas).unwrap().first_selected.resolve(&editor.app.world), Some(target));
    let tree = editor.inspector(200.0);
    assert!(rect(&tree, "CanvasEdit_CanvasSortOrder").width >= 64.0);
    assert!(rect(&tree, FIRST).width >= 140.0);
    assert!(rect(&tree, "CanvasFirstSelectedActions").y > rect(&tree, FIRST).y);
    assert!(caption(&tree, &format!("{FIRST}::lbl")).contains("…"));
    assert!(rect(&tree, "CanvasSendNavToggle").y < rect(&tree, FIRST).y);
    assert!(rect(&tree, "CanvasFocusDiagBanner").y > rect(&tree, FIRST).y);
    hit(&tree, "CanvasPingFirstSelectedBtn");
    let before = editor.tx();
    editor.command("CanvasSendNavToggle");
    assert!(find_rect(&editor.inspector(200.0), "CanvasNavDisabledHint").is_some());
    assert_eq!(editor.tx(), before + 1);
    editor.state.undo(&mut editor.app).unwrap();

    editor.select(source);
    let tree = editor.ui(1600.0, 900.0);
    let body = rect(&tree, "InspectorBody");
    let right = rect(&tree, "UiNavRightPickBtn");
    editor.state.insp_scroll = (right.y - body.y - body.height * 0.5).max(0.0);
    let tree = editor.ui(1600.0, 900.0);
    let from = center(rect(&tree, &format!("EntityRow_{}", target.to_bits())));
    let to = center(rect(&tree, "UiNavRightPickBtn"));
    hit(&tree, "UiNavRightPickBtn");
    editor.cursor(&tree, from);
    editor.mouse(&tree, MouseButton::Left, ElementState::Pressed);
    assert_eq!(editor.state.inspected_entity(), Some(source));
    editor.cursor(&tree, to);
    assert_eq!(editor.state.canvas_nav.drop_slot, Some("UiNavRightPickBtn"));
    let highlighted = editor.ui(1600.0, 900.0);
    assert_eq!(highlighted.iter().find(|(_, n)| n.name == "UiNavRightPickBtn").unwrap().1.style.border_color, pk::OK);
    editor.mouse(&highlighted, MouseButton::Left, ElementState::Released);
    assert_eq!(editor.app.world.get::<UiNavigation>(source).unwrap().select_on_right.resolve(&editor.app.world), Some(target));

    let before = editor.tx();
    let tree = editor.ui(1600.0, 900.0);
    editor.cursor(&tree, center(rect(&tree, &format!("EntityRow_{}", source.to_bits()))));
    editor.mouse(&tree, MouseButton::Left, ElementState::Pressed);
    editor.cursor(&tree, center(rect(&tree, "UiNavRightPickBtn")));
    let rejected = editor.ui(1600.0, 900.0);
    assert_eq!(rejected.iter().find(|(_, n)| n.name == "UiNavRightPickBtn").unwrap().1.style.border_color, pk::ERR);
    assert!(caption(&rejected, "CanvasControls::Tooltip").contains("different entity"));
    editor.mouse(&rejected, MouseButton::Left, ElementState::Released);
    assert_eq!(editor.tx(), before);

    for width in [200.0, 248.0, 260.0, 300.0, 420.0] {
        let tree = editor.inspector(width);
        for dir in DIRECTIONS {
            let pick = rect(&tree, dir.picker);
            let scene = rect(&tree, dir.scene);
            assert!(pick.width >= 140.0, "{} {width} {}", dir.picker, pick.width);
            assert_eq!([scene.width, scene.height], [24.0, 24.0]);
            assert!(pick.x + pick.width <= scene.x && scene.x + scene.width <= width);
            hit(&tree, dir.picker);
            hit(&tree, dir.scene);
        }
    }

    editor.command("UiNavDownScenePickBtn");
    let tree = editor.ui(1600.0, 900.0);
    let scene = rect(&tree, "scene_view");
    let frame = crate::rect_tool::viewport_frame(&mut editor.app, scene, &editor.state);
    let hit = center(frame.clipped_screen_rect(cross).unwrap());
    editor.cursor(&tree, hit);
    let tree = editor.ui(1600.0, 900.0);
    assert!(find_rect(&tree, "scene_view::nav_pick_banner").is_some());
    editor.mouse(&tree, MouseButton::Left, ElementState::Pressed);
    assert!(editor.state.canvas_nav.pick.is_none());
    assert_eq!(editor.app.world.get::<UiNavigation>(source).unwrap().select_on_down.resolve(&editor.app.world), Some(cross));
    editor.command("UiNavUpScenePickBtn");
    editor.input.route_key(crate::keyboard::EditorKeyInput { code: Some(KeyCode::Escape), pressed: true, repeat: false, text: None }, &mut editor.state, &mut editor.app, None);
    assert!(editor.state.canvas_nav.pick.is_none());
    editor.command("UiNavUpScenePickBtn");
    editor.mouse(&tree, MouseButton::Right, ElementState::Pressed);
    assert!(editor.state.canvas_nav.pick.is_none());
    assert_ne!(editor.state.open_menu, OpenMenu::SceneContext);
}

#[test]
fn canvas_nav_flow_scene_only_and_delete_undo_reconnect() {
    let mut editor = Editor::new();
    let root = editor.canvas("Canvas");
    let source = editor.button(root, "Source", 0, [-140.0, 0.0]);
    let target = editor.button(root, "Target", 1, [140.0, 0.0]);
    editor.app.world.entity_mut(source).insert(UiNavigation { mode: Mode::Explicit, select_on_up: Binding::Missing(99999), ..Default::default() });
    editor.app.tick_edit_only();
    editor.select(root);
    editor.command(&format!("CanvasPick_{FIRST}_{}", target.to_bits()));
    editor.select(source);
    editor.command(&format!("CanvasPick_UiNavRightPickBtn_{}", target.to_bits()));
    editor.command("UiNavVisualizeToggle");
    let before = editor.tx();
    editor.state.open_dock_panel("game_view", "Game", &[]);
    editor.state.open_dock_panel("scene_view", "Scene", &["game_view"]);
    let mut tree = UiTree::new();
    crate::viewport_tabs::build_scene_pane(&mut tree, &mut editor.app, &editor.state, 640.0, 480.0);
    assert!(tree.iter().any(|(_, n)| n.name == "scene_view::nav_first"));
    for color in [pk::OK, pk::WARN, pk::ERR] {
        assert!(tree.iter().any(|(_, n)| n.name == "scene_view::nav_stroke" && n.style.fill_color == color && n.style.corner_radius == 0.0));
    }
    let mut game = UiTree::new();
    crate::viewport_tabs::build_game_pane(&mut game, &mut editor.app, &editor.state, 640.0, 480.0);
    assert!(!game.iter().any(|(_, n)| n.name.starts_with("scene_view::nav_")));
    assert_eq!(editor.tx(), before);

    let binding = editor.app.world.get::<UiCanvas>(root).unwrap().first_selected;
    editor.select(target);
    editor.state.delete_selected(&mut editor.app);
    assert_eq!(editor.tx(), before + 1);
    let missing = editor.app.world.get::<UiCanvas>(root).unwrap().first_selected;
    assert!(matches!(missing, Binding::Missing(_)) && missing != binding);
    assert_eq!(editor.app.world.get::<UiNavigation>(source).unwrap().select_on_right, missing);
    editor.select(root);
    let tree = editor.inspector(200.0);
    assert!(caption(&tree, "CanvasFocusDiagBanner::help").contains("FocusFirstSelectedInvalid"));
    assert_eq!(crate::canvas_nav_ui::badge(&editor.app, root), Some(("!First", pk::ERR)));
    assert_eq!(crate::canvas_nav_ui::badge(&editor.app, source), Some(("!Nav", pk::ERR)));
    editor.state.undo(&mut editor.app).unwrap();
    let restored = editor.app.world.get::<UiCanvas>(root).unwrap().first_selected.resolve(&editor.app.world).unwrap();
    assert_eq!(editor.app.world.get::<UiNavigation>(source).unwrap().select_on_right.resolve(&editor.app.world), Some(restored));
    assert_eq!(editor.tx(), before);
    editor.state.redo(&mut editor.app).unwrap();
    assert_eq!(editor.app.world.get::<UiCanvas>(root).unwrap().first_selected, missing);
    editor.command("CanvasBindFirstFocusableBtn");
    assert_eq!(editor.app.world.get::<UiCanvas>(root).unwrap().first_selected.resolve(&editor.app.world), Some(source));
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(editor.app.world.get::<UiCanvas>(root).unwrap().first_selected, missing);
    editor.select(source);
    editor.command("UiNavClearMissingBtn");
    assert_eq!(crate::canvas_nav_ui::badge(&editor.app, source), None);
    editor.state.undo(&mut editor.app).unwrap();
    assert_eq!(crate::canvas_nav_ui::badge(&editor.app, source), Some(("!Nav", pk::ERR)));
}

#[test]
fn canvas_nav_flow_toolbar_wrap_and_reciprocal_offsets() {
    let mut editor = Editor::new();
    let canvas = editor.canvas("Canvas");
    let from = editor.button(canvas, "Left", 0, [-110.0, 0.0]);
    let to = editor.button(canvas, "Right", 1, [110.0, 0.0]);
    editor.app.world.entity_mut(from).insert(UiNavigation { mode: Mode::Horizontal, wrap_around: true, ..Default::default() });
    editor.app.tick_edit_only();
    editor.select(from);
    editor.command(FLOW);
    for [w, h] in [[880.0, 640.0], [1024.0, 720.0], [1600.0, 900.0]] {
        let tree = editor.ui(w, h);
        let pane = rect(&tree, "ScenePane");
        let flow = rect(&tree, FLOW);
        assert!(flow.x >= pane.x && flow.x + flow.width <= pane.x + pane.width);
        assert!(rect(&tree, "Scene2DBtn").x + rect(&tree, "Scene2DBtn").width <= flow.x);
        hit(&tree, FLOW);
        if w < 1600.0 { assert_eq!([flow.width, flow.height], [22.0, 22.0]); }
    }

    let mut tree = UiTree::new();
    crate::viewport_tabs::build_scene_pane(&mut tree, &mut editor.app, &editor.state, 900.0, 500.0);
    let blue = [56.0 / 255.0, 189.0 / 255.0, 248.0 / 255.0, 0.72];
    let strokes = |tree: &UiTree| tree.iter().filter_map(|(_, n)| {
        (n.name == "scene_view::nav_stroke" && n.style.fill_color == blue && n.style.height == Some(1.5)).then_some(n.style.width.unwrap_or(0.0))
    }).collect::<Vec<_>>();
    let widths = strokes(&tree);
    assert!(widths.iter().any(|w| *w > 22.0) && widths.iter().filter(|w| **w == 6.0).count() > 1);

    let right = Binding::bind_in_world(&editor.app.world, to);
    let left = Binding::bind_in_world(&editor.app.world, from);
    editor.app.world.entity_mut(from).insert(UiNavigation { mode: Mode::Explicit, select_on_right: right, ..Default::default() });
    editor.app.world.entity_mut(to).insert(UiNavigation { mode: Mode::Explicit, select_on_left: left, ..Default::default() });
    editor.state.canvas_nav.alt = true;
    let viewport = UiRect { x: 0.0, y: 0.0, width: 900.0, height: 500.0 };
    let frame = crate::rect_tool::viewport_frame(&mut editor.app, viewport, &editor.state);
    let y = center(frame.clipped_screen_rect(from).unwrap())[1];
    let mut tree = UiTree::new();
    let parent = tree.spawn("scene_view", me_ui::WidgetKind::Panel, Default::default());
    crate::canvas_nav_gizmos::draw(&mut tree, parent, &mut editor.app, &editor.state, viewport, false);
    let offsets: Vec<_> = tree.iter().filter_map(|(_, n)| {
        if n.name != "scene_view::nav_stroke" || n.style.fill_color != pk::OK || n.style.width? < 22.0 { return None; }
        Some(n.style.absolute_pos?[1] + 0.75 - y)
    }).collect();
    assert_eq!(offsets, [3.5, -3.5]);
}
