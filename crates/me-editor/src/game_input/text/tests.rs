use super::*;
use crate::controls::EditorInputController;
use crate::controls_ctx::find_named_rect;
use crate::game_input::GameInputState;
use crate::keyboard::EditorKeyInput;
use me_ecs::ParentEntity;
use me_platform::{GamepadButton, GamepadId, GamepadState, MouseButton as GameMouseButton};
use me_scene::{CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiButton, UiCanvas, UiImage, UiInputField, UiText};
use me_ui::{FlexDir, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::{CanvasFocusState, SelectableVisualState};
use winit::dpi::PhysicalPosition;
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::{KeyCode as NativeKey, ModifiersState};

struct Editor {
    controls: EditorInputController,
    state: EditorState,
    app: App,
    tree: UiTree,
    field: Entity,
    confirm: Entity,
    scroll: Entity,
    list_item: Entity,
}

impl Editor {
    fn new() -> Self {
        let mut tree = UiTree::new();
        let root = tree.spawn("root", WidgetKind::Panel, UiStyle { direction: FlexDir::Row, width: Some(540.0), height: Some(300.0), ..Default::default() });
        let scene = tree.spawn("scene_view", WidgetKind::ViewportSlot { view_id: 0, title: "Scene".into() }, UiStyle { width: Some(140.0), height: Some(300.0), ..Default::default() });
        let search = tree.spawn("HierarchySearchInput", WidgetKind::Panel, UiStyle { width: Some(120.0), height: Some(25.0), ..Default::default() });
        let game = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() }, UiStyle { width: Some(400.0), height: Some(300.0), ..Default::default() });
        tree.add_child(root, scene);
        tree.add_child(scene, search);
        tree.add_child(root, game);
        tree.set_root(root);
        tree.compute_layout(540.0, 300.0);

        let mut app = crate::build_editor_app(true);
        let world = &mut app.world;
        let canvas = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
        let field = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [-90.0, 65.0], size_delta: [150.0, 42.0], ..Default::default() },
            UiInputField { character_limit: 8, ..Default::default() })).id();
        let label = world.spawn((ParentEntity(field), RectTransform { size_delta: [140.0, 32.0], ..Default::default() }, UiText::default())).id();
        world.get_mut::<UiInputField>(field).unwrap().text_entity = RuntimeCanvasEntityBinding::bind(label);
        let confirm = world.spawn((me_scene::SceneName("Confirm".into()), ParentEntity(canvas), RectTransform { anchored_position: [90.0, 65.0], size_delta: [110.0, 42.0], ..Default::default() }, UiImage::default(), UiButton::default())).id();
        let scroll = world.spawn((ParentEntity(canvas), RectTransform { anchored_position: [0.0, -65.0], size_delta: [240.0, 100.0], ..Default::default() })).id();
        let content = world.spawn((ParentEntity(scroll), RectTransform { anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], pivot: [0.5, 1.0], size_delta: [240.0, 220.0], ..Default::default() })).id();
        let list_item = world.spawn((ParentEntity(content), RectTransform { anchor_min: [0.5, 1.0], anchor_max: [0.5, 1.0], anchored_position: [0.0, -37.0], size_delta: [220.0, 48.0], ..Default::default() }, UiImage::default(), UiButton::default())).id();
        world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), ..Default::default() });
        app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.5 });
        let mut state = EditorState::default();
        state.enter_play_mode(&mut app);
        state.game_window_focus(&mut app, true);
        let slot = find_named_rect(&tree, "game_view").unwrap();
        state.sync_game_slot(&mut app, slot);
        Self { controls: EditorInputController::default(), state, app, tree, field, confirm, scroll, list_item }
    }

    fn runtime(&self) -> &CanvasRuntime { self.app.world.resource::<CanvasRuntime>() }
    fn value(&self) -> &str { &self.app.world.get::<UiInputField>(self.field).unwrap().text }
    fn point(&self, entity: Entity) -> [f32; 2] {
        let frame = self.runtime().frame();
        frame.view().unwrap().viewport.target_to_window(frame.project_local(entity, [0.0; 2]).unwrap()).unwrap()
    }

    fn mouse(&mut self, point: [f32; 2], edge: ElementState) {
        self.controls.cursor_px = point;
        self.controls.handle_mouse_button(MouseButton::Left, edge, &self.tree, &mut self.state, &mut self.app, None);
        self.sync_text_owner();
    }

    fn click(&mut self, point: [f32; 2]) {
        self.mouse(point, ElementState::Pressed);
        self.mouse(point, ElementState::Released);
    }

    fn key(&mut self, code: NativeKey, text: Option<&str>) {
        for pressed in [true, false] {
            self.key_edge(code, pressed, text);
        }
    }

    fn key_edge(&mut self, code: NativeKey, pressed: bool, text: Option<&str>) {
        self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text }, &mut self.state, &mut self.app, None);
    }

    fn ime(&mut self, event: Ime) { self.state.route_native_ime(&mut self.app, event); }
    fn flush(&mut self) {
        self.state.flush_game_input(&mut self.app);
        self.sync_text_owner();
    }

    fn sync_text_owner(&mut self) {
        let request = self.runtime().nav_ime_request(&self.app.world);
        self.state.sync_text_owner(&self.app, request);
    }
}

#[test]
fn game_canvas_text_handoff_commit_cancel_and_same_click() {
    let mut editor = Editor::new();
    editor.click([30.0, 10.0]);
    assert_eq!(editor.state.focused_input, FocusedInput::HierarchySearch);
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Preedit("jia".into(), None));

    let field = editor.point(editor.field);
    editor.click(field);
    assert_eq!(editor.runtime().focused_input(), Some(editor.field));
    assert_eq!(editor.state.focused_input, FocusedInput::None);
    editor.ime(Ime::Commit("旧".into()));
    assert!(editor.value().is_empty());
    editor.key(NativeKey::KeyW, Some("w"));
    editor.flush();
    assert_eq!(editor.value(), "w");
    assert!(editor.app.world.resource::<crate::game_input::GameInputState>().0.typed_chars.is_empty());
    editor.controls.modifiers = ModifiersState::SHIFT;
    editor.key(NativeKey::Space, Some(" "));
    editor.controls.modifiers = ModifiersState::CONTROL;
    for code in [NativeKey::KeyS, NativeKey::KeyZ] { editor.key(code, None); }
    editor.controls.modifiers = ModifiersState::empty();
    editor.flush();
    assert_eq!(editor.value(), "w ");
    assert!(editor.state.dock.maximized.is_none());
    assert!(!editor.state.scene_dirty);
    for key in [KeyCode::Space, KeyCode::S, KeyCode::Z] {
        let input = &editor.app.world.resource::<GameInputState>().0;
        assert!(!input.is_key_just_pressed(key) && !input.is_key_just_released(key));
    }
    editor.key(NativeKey::Backspace, None);
    editor.flush();
    assert_eq!(editor.value(), "w");
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Preedit("zhong".into(), Some((0, 5))));
    editor.key(NativeKey::Escape, None);
    editor.ime(Ime::Preedit(String::new(), None));
    editor.ime(Ime::Disabled);
    editor.flush();
    assert_eq!(editor.value(), "w");
    assert_eq!(editor.runtime().focused_input(), Some(editor.field));
    assert!(editor.state.game_captured());
    assert_eq!(editor.runtime().focus_state(), CanvasFocusState::Editing);

    editor.ime(Ime::Enabled);
    editor.key(NativeKey::Enter, Some("\r"));
    editor.ime(Ime::Commit("中文输入测试甲乙".into()));
    assert!(editor.state.game_input.platform.typed_chars.is_empty());
    assert_eq!(editor.state.game_input.platform.ime.committed, "中文输入测试甲乙");
    editor.ime(Ime::Disabled);
    editor.flush();
    assert_eq!(editor.value(), "w中文输入测试甲");
    assert_eq!(editor.runtime().focused_input(), Some(editor.field));
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Preedit("discard".into(), None));
    editor.click(editor.point(editor.confirm));
    assert_eq!(editor.runtime().focused_input(), None);
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    assert_eq!(editor.value(), "w中文输入测试甲");

    editor.click(editor.point(editor.field));
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Preedit("discard".into(), None));
    editor.click([30.0, 10.0]);
    editor.ime(Ime::Commit("旧".into()));
    assert!(editor.state.hierarchy_search.is_empty());
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Commit("新".into()));
    assert_eq!(editor.state.hierarchy_search, "新");

    editor.click(editor.point(editor.field));
    editor.key(NativeKey::Home, None);
    editor.key(NativeKey::Delete, None);
    editor.flush();
    assert_eq!(editor.value(), "中文输入测试甲");
    editor.key(NativeKey::Escape, None);
    editor.flush();
    assert_eq!(editor.value(), "w中文输入测试甲");
    assert!(editor.state.game_captured());
    assert_eq!(editor.runtime().focus_state(), CanvasFocusState::None);
    assert_eq!(editor.runtime().focused_entity(), None);
    editor.key(NativeKey::Escape, None);
    editor.flush();
    assert!(!editor.state.game_input.captured);
    assert_eq!(editor.runtime().focused_entity(), None);

    editor.click(editor.point(editor.field));
    editor.ime(Ime::Enabled);
    editor.ime(Ime::Preedit("discard".into(), None));
    editor.state.game_window_focus(&mut editor.app, false);
    editor.ime(Ime::Commit("旧".into()));
    assert_eq!(editor.runtime().focused_input(), None);
    assert!(!editor.state.game_input.captured);
    assert_eq!(editor.value(), "w中文输入测试甲");
    editor.state.exit_play_mode(&mut editor.app);
    let mut fields = editor.app.world.query::<&UiInputField>();
    assert!(fields.single(&editor.app.world).unwrap().text.is_empty());
}

#[test]
fn game_canvas_focus_consumes_keyboard_pointer_and_gamepad_snapshot() {
    let mut editor = Editor::new();
    editor.click(editor.point(editor.confirm));
    editor.flush();
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    assert_eq!(crate::game_nav_bridge::game_focus_label(&editor.app), "Focus: Confirm (Selected)");
    let mouse = &editor.app.world.resource::<GameInputState>().0;
    assert!(!mouse.is_mouse_just_pressed(GameMouseButton::Left) && !mouse.is_mouse_just_released(GameMouseButton::Left));

    editor.key(NativeKey::Space, Some(" "));
    editor.key(NativeKey::KeyW, Some("w"));
    editor.flush();
    assert_eq!(editor.runtime().click_count(editor.confirm), 2);
    let keyboard = &editor.app.world.resource::<GameInputState>().0;
    assert_eq!(keyboard.typed_chars, "w");
    assert!(!keyboard.is_key_just_pressed(KeyCode::Space) && !keyboard.is_key_just_released(KeyCode::Space));
    assert!(keyboard.is_key_just_pressed(KeyCode::W) && keyboard.is_key_just_released(KeyCode::W));

    let id = GamepadId(7);
    let mut pad = GamepadState::default();
    pad.update([GamepadButton::South, GamepadButton::West].into_iter().collect(), me_base::Vec2::ZERO);
    editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(id, pad)], None);
    assert_eq!(editor.runtime().click_count(editor.confirm), 2);
    let snapshot = editor.app.world.resource::<GameInputState>().1[0].1;
    assert!(!snapshot.just_pressed.contains(GamepadButton::South) && !snapshot.pressed.contains(GamepadButton::South));
    assert!(snapshot.just_pressed.contains(GamepadButton::West) && snapshot.pressed.contains(GamepadButton::West));
    pad.begin_frame();
    pad.update([GamepadButton::West].into_iter().collect(), me_base::Vec2::ZERO);
    editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(id, pad)], None);
    assert_eq!(editor.runtime().click_count(editor.confirm), 3);
    assert!(!editor.app.world.resource::<GameInputState>().1[0].1.just_released.contains(GamepadButton::South));

    editor.click([150.0, 5.0]);
    editor.flush();
    assert_eq!(editor.runtime().focused_entity(), None);
    let mouse = &editor.app.world.resource::<GameInputState>().0;
    assert!(mouse.is_mouse_just_pressed(GameMouseButton::Left) && mouse.is_mouse_just_released(GameMouseButton::Left));
}

#[test]
fn game_canvas_focus_freeze_step_and_window_loss_cancel_pending_submit() {
    use crate::tool_state::frame_debugger_actions::Status;
    let mut editor = Editor::new();
    editor.click(editor.point(editor.confirm));
    editor.flush();
    editor.key_edge(NativeKey::Enter, true, None);
    editor.flush();
    assert_eq!(editor.runtime().selectable_visual_state(&editor.app.world, editor.confirm), SelectableVisualState::Pressed);
    editor.state.tools.frame_dbg.status = Status::Frozen;
    editor.flush();
    assert!(editor.state.game_capture_owned() && !editor.state.game_captured());
    assert_eq!(editor.runtime().focused_entity(), Some(editor.confirm));
    assert_eq!(editor.runtime().selectable_visual_state(&editor.app.world, editor.confirm), SelectableVisualState::Focused);
    editor.key_edge(NativeKey::Enter, false, None);
    editor.key(NativeKey::KeyW, Some("w"));
    editor.flush();
    let input = &editor.app.world.resource::<GameInputState>().0;
    assert!(!input.is_key_just_released(KeyCode::Enter) && !input.is_key_just_pressed(KeyCode::W));

    editor.state.tools.frame_dbg.status = Status::Disabled;
    editor.flush();
    assert!(editor.state.game_captured());
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    editor.controls.modifiers = ModifiersState::CONTROL | ModifiersState::ALT;
    editor.key(NativeKey::KeyP, None);
    editor.controls.modifiers = ModifiersState::empty();
    assert!(editor.state.is_paused);
    assert_eq!(editor.state.play_step_count, 1);
    assert_eq!(editor.runtime().focused_entity(), Some(editor.confirm));
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    assert!(!editor.app.world.resource::<GameInputState>().0.is_key_just_pressed(KeyCode::P));

    editor.state.game_window_focus(&mut editor.app, false);
    assert!(!editor.state.game_capture_owned());
    assert_eq!(editor.runtime().focused_entity(), None);
    assert_eq!(crate::game_nav_bridge::game_focus_label(&editor.app), "Focus: None");

    editor.state.toggle_audio_pause(&mut editor.app);
    editor.state.game_window_focus(&mut editor.app, true);
    editor.click(editor.point(editor.confirm));
    assert_eq!(editor.runtime().click_count(editor.confirm), 2);
}

#[test]
fn game_canvas_stop_button_clears_capture_and_restores_snapshot() {
    let mut editor = Editor::new();
    let scene = editor.tree.get(editor.tree.root().unwrap()).unwrap().children[0];
    let stop = editor.tree.spawn("PlayButton", WidgetKind::Button { label: "Stop".into(), hovered: false, pressed: false },
        UiStyle { width: Some(100.0), height: Some(25.0), ..Default::default() });
    editor.tree.add_child(scene, stop);
    editor.tree.compute_layout(540.0, 300.0);
    let stop = find_named_rect(&editor.tree, "PlayButton").unwrap();
    editor.app.world.get_mut::<UiInputField>(editor.field).unwrap().text = "Play only".into();
    editor.mouse(editor.point(editor.confirm), ElementState::Pressed);
    assert!(editor.state.game_captured());
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_some());

    editor.mouse([stop.x + stop.width * 0.5, stop.y + stop.height * 0.5], ElementState::Pressed);
    assert!(!editor.state.is_playing && !editor.state.game_capture_owned());
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_none());
    assert!(editor.app.world.query::<&UiInputField>().single(&editor.app.world).unwrap().text.is_empty());
}

#[test]
fn game_capture_pause_toolbar_and_escape_keep_transport_edges_out_of_game() {
    let mut editor = Editor::new();
    let scene = editor.tree.get(editor.tree.root().unwrap()).unwrap().children[0];
    let pause = editor.tree.spawn("PauseButton", WidgetKind::Button { label: "Pause".into(), hovered: false, pressed: false },
        UiStyle { width: Some(100.0), height: Some(25.0), ..Default::default() });
    editor.tree.add_child(scene, pause);
    editor.tree.compute_layout(540.0, 300.0);
    let pause = find_named_rect(&editor.tree, "PauseButton").unwrap();
    let pause = [pause.x + pause.width * 0.5, pause.y + pause.height * 0.5];
    editor.click(editor.point(editor.confirm));
    assert!(editor.state.game_captured());
    editor.click(pause);
    assert!(editor.state.is_paused && editor.state.game_capture_owned() && !editor.state.game_captured());
    editor.click(pause);
    editor.flush();
    assert!(editor.state.game_captured());
    let mouse = &editor.app.world.resource::<GameInputState>().0;
    assert!(!mouse.is_mouse_just_pressed(GameMouseButton::Left) && !mouse.is_mouse_just_released(GameMouseButton::Left));

    editor.controls.modifiers = ModifiersState::CONTROL | ModifiersState::SHIFT | ModifiersState::ALT;
    editor.key(NativeKey::KeyP, None);
    assert!(!editor.state.is_paused && editor.state.is_playing && editor.state.play_step_count == 0);
    editor.controls.modifiers = ModifiersState::empty();
    editor.click(pause);
    editor.key(NativeKey::Escape, None);
    editor.flush();
    assert!(editor.state.is_paused && !editor.state.game_capture_owned());
    assert!(editor.runtime().focused_entity().is_none());
    editor.click(pause);
    assert!(!editor.state.is_paused && !editor.state.game_capture_owned());
    editor.click(editor.point(editor.confirm));
    assert!(editor.state.game_captured());
}

#[test]
fn game_capture_stop_restores_previous_maximize_even_if_preference_changed() {
    let mut editor = Editor::new();
    editor.state.exit_play_mode(&mut editor.app);
    assert!(editor.state.dock.is_tab_present("inspector"));
    editor.state.dock.maximized = Some(me_ui::DockTab::new("inspector", "Inspector", true));
    editor.state.game_maximize_on_play = true;
    editor.state.enter_play_mode(&mut editor.app);
    assert!(editor.state.dock.is_tab_active("game_view"));
    editor.state.game_maximize_on_play = false;
    editor.state.exit_play_mode(&mut editor.app);
    assert!(editor.state.dock.is_tab_active("inspector"));
    assert!(!editor.state.game_capture_owned());
}

#[test]
fn game_capture_stats_hud_owns_its_rectangle_in_the_real_game_pane() {
    let mut editor = Editor::new();
    editor.state.game_show_stats = true;
    let mut tree = UiTree::new();
    let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, 500.0, 430.0);
    tree.set_root(pane);
    tree.compute_layout(500.0, 430.0);
    let stats = find_named_rect(&tree, "GameStatsOverlay").unwrap();
    let game = find_named_rect(&tree, "game_view").unwrap();
    let point = [(stats.x + 10.0).max(game.x + 1.0), (stats.y + 10.0).max(game.y + 1.0)];
    assert!(stats.contains(point[0], point[1]) && game.contains(point[0], point[1]));
    assert_eq!(crate::controls_ctx::hover_name(&tree, point[0], point[1]), "GameStatsOverlay");
    assert!(!crate::game_input::game_view_hit(&tree, point));
    assert!(crate::game_input::game_view_hit(&tree, [game.x + 1.0, game.y + game.height - 2.0]));
    assert!(!crate::game_input::game_view_hit(&tree, [game.x + 1.0, game.y - 2.0]));
}

#[test]
fn game_capture_stats_blocks_new_mouse_touch_and_wheel_but_releases_an_existing_drag() {
    use me_ui::pointer::PointerAction;
    use me_ui_bridge::{CanvasTouchKey, CanvasTouchPhase};
    let mut editor = Editor::new();
    let game = find_named_rect(&editor.tree, "game_view").unwrap();
    let game_node = editor.tree.iter().find(|(_, node)| node.name == "game_view").unwrap().0;
    let confirm = editor.point(editor.confirm);
    let style_at = |point: [f32; 2]| UiStyle { width: Some(32.0), height: Some(32.0), overlay: true,
        absolute_pos: Some([point[0] - game.x - 16.0, point[1] - game.y - 16.0]), ..Default::default() };
    let hud = editor.tree.spawn("GameStatsOverlay", WidgetKind::Panel, style_at(confirm));
    editor.tree.add_child(game_node, hud);
    editor.tree.compute_layout(540.0, 300.0);
    editor.click(confirm);
    assert_eq!(editor.runtime().click_count(editor.confirm), 0);
    assert!(!editor.state.game_capture_owned());
    let touch = CanvasTouchKey { window: 1, device: winit::event::DeviceId::dummy(), raw_id: 1 };
    assert!(editor.state.game_touch(&mut editor.app, &editor.tree, touch, CanvasTouchPhase::Down, confirm));
    editor.state.game_touch(&mut editor.app, &editor.tree, touch, CanvasTouchPhase::Up, confirm);
    assert_eq!(editor.runtime().click_count(editor.confirm), 0);

    let scroll = editor.point(editor.list_item);
    editor.tree.set_style(hud, style_at(scroll));
    editor.tree.compute_layout(540.0, 300.0);
    editor.click(confirm);
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    let before = editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position;
    editor.controls.cursor_px = scroll;
    editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -36.0)), Some(&editor.tree), &mut editor.state, &mut editor.app);
    assert_eq!(editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position, before);

    editor.mouse(confirm, ElementState::Pressed);
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_some());
    assert!(editor.state.game_pointer_with_hover(&editor.tree, scroll, PointerAction::Move, "GameStatsOverlay"));
    assert!(matches!(editor.state.game_input.pointer.last(), Some((PointerAction::Move, None, _))));
    editor.mouse(scroll, ElementState::Released);
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_none());
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
    editor.tree.set_style(hud, style_at(confirm));
    editor.tree.compute_layout(540.0, 300.0);
    editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -36.0)), Some(&editor.tree), &mut editor.state, &mut editor.app);
    assert_ne!(editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position, before);
}

#[test]
fn game_pointer_reuses_hover_and_routes_outside_until_release() {
    use me_ui::pointer::PointerAction;
    let mut editor = Editor::new();
    let confirm = editor.point(editor.confirm);
    let outside = [30.0, confirm[1]];
    let left = GameMouseButton::Left;
    assert!(!editor.state.game_pointer_with_hover(&editor.tree, confirm, PointerAction::Move, "game_view"));
    editor.state.flush_game_pointer(&mut editor.app);
    assert_eq!(editor.state.game_input.last_hit, Some(editor.confirm));
    assert!(!editor.state.game_pointer_with_hover(&editor.tree, outside, PointerAction::Move, "scene_view"));
    editor.state.flush_game_pointer(&mut editor.app);
    assert!(editor.state.game_input.last_hit.is_none());

    editor.mouse(confirm, ElementState::Pressed);
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_some());

    assert!(editor.state.game_pointer_with_hover(&editor.tree, outside, PointerAction::Move, "scene_view"));
    assert!(matches!(editor.state.game_input.pointer.last(), Some((PointerAction::Move, Some(point), _)) if *point == outside));
    editor.mouse(outside, ElementState::Released);
    assert!(editor.runtime().pointer_capture(me_ui_bridge::MOUSE_POINTER_ID).is_none());
    assert!(!editor.state.game_input.routed_mouse_buttons.contains(&left));
    assert_eq!(editor.runtime().click_count(editor.confirm), 0);

    editor.state.dock.maximized = Some(me_ui::DockTab::new("scene_view", "Scene", true));
    assert!(!editor.state.game_pointer_with_hover(&editor.tree, confirm, PointerAction::Move, "game_view"));
    assert!(editor.state.game_input.pointer.is_empty());
}

#[test]
fn game_canvas_focus_step_advances_repeat_once_by_fixed_dt() {
    let mut editor = Editor::new();
    editor.click(editor.point(editor.confirm));
    editor.flush();
    editor.key_edge(NativeKey::Tab, true, None);
    editor.flush();
    let before = editor.runtime().focused_entity();
    assert!(before.is_some_and(|entity| entity != editor.confirm));
    editor.state.flush_game_input_frame(&mut editor.app, 0.390, &[], None);
    assert_eq!(editor.runtime().focused_entity(), before);
    let elapsed = editor.app.world.resource::<me_app::Time>().elapsed_seconds;
    let fixed = f64::from(editor.app.world.resource::<me_app::Time>().fixed_dt);
    editor.state.step_play_frame(&mut editor.app);
    assert!(editor.state.is_paused);
    assert_eq!(editor.state.play_step_count, 1);
    assert!((editor.app.world.resource::<me_app::Time>().elapsed_seconds - elapsed - fixed).abs() < 1e-7);
    let after = editor.runtime().focused_entity();
    assert!(after.is_some_and(|entity| Some(entity) != before));
    editor.state.flush_game_input_frame(&mut editor.app, 0.500, &[], None);
    assert_eq!(editor.runtime().focused_entity(), after);

    editor.key_edge(NativeKey::Tab, false, None);
    editor.key_edge(NativeKey::Tab, true, None);
    for _ in 0..32 { editor.state.step_play_frame(&mut editor.app); }
    assert_eq!(editor.runtime().focused_entity(), after);
    assert_eq!(editor.state.play_step_count, 33);
}

#[test]
fn game_canvas_reverse_tab_fixed_steps_and_lifecycle_replay() { reverse_tab_fixed_steps_and_lifecycle_replay(); }

pub(crate) fn reverse_tab_fixed_steps_and_lifecycle_replay() {
    use crate::tool_state::frame_debugger_actions::Status;
    use me_platform::action_model::ConflictPolicy;
    let mut editor = Editor::new();
    editor.click(editor.point(editor.confirm));
    editor.flush();
    editor.controls.modifiers = ModifiersState::SHIFT;
    editor.state.game_modifiers(&mut editor.app, me_platform::Modifiers { shift: true, ..Default::default() });
    editor.key_edge(NativeKey::Tab, true, None);
    editor.flush();
    let first = editor.runtime().focused_entity();
    assert!(first.is_some_and(|entity| entity != editor.confirm));
    editor.state.flush_game_input_frame(&mut editor.app, 0.390, &[], None);
    assert_eq!(editor.runtime().focused_entity(), first);
    editor.state.step_play_frame(&mut editor.app);
    let second = editor.runtime().focused_entity();
    assert!(second.is_some_and(|entity| Some(entity) != first));
    for _ in 0..20 { editor.state.step_play_frame(&mut editor.app); }
    assert_ne!(editor.runtime().focused_entity(), second);

    editor.state.tools.frame_dbg.status = Status::Frozen;
    editor.flush();
    assert!(editor.state.game_input.canvas_tab_shift.is_none());
    editor.state.tools.frame_dbg.status = Status::Disabled;
    editor.flush();
    let frozen = editor.runtime().focused_entity();
    for _ in 0..32 { editor.state.step_play_frame(&mut editor.app); }
    assert_eq!(editor.runtime().focused_entity(), frozen);
    editor.state.game_window_focus(&mut editor.app, false);
    assert!(editor.state.game_input.canvas_tab_shift.is_none());
    assert_eq!(editor.runtime().focused_entity(), None);
    editor.state.game_window_focus(&mut editor.app, true);
    editor.state.toggle_audio_pause(&mut editor.app);
    editor.click(editor.point(editor.confirm));
    editor.key_edge(NativeKey::Tab, false, None);
    editor.key_edge(NativeKey::Tab, true, None);
    editor.flush();
    assert_eq!(editor.state.game_input.canvas_tab_shift, Some(true));
    editor.app.world.resource_mut::<me_script::ScriptActionState>().evaluator_mut().start_interactive_rebind("Gameplay/Jump", 0, ConflictPolicy::Reject, None).unwrap();
    assert!(editor.state.game_input.actions.listening(&editor.app.world));
    editor.state.step_play_frame(&mut editor.app);
    assert!(editor.state.game_input.canvas_tab_shift.is_none());
    let listening = editor.runtime().focused_entity();
    for _ in 0..32 { editor.state.step_play_frame(&mut editor.app); }
    assert_eq!(editor.runtime().focused_entity(), listening);
    editor.app.world.resource_mut::<me_script::ScriptActionState>().evaluator_mut().cancel_interactive_rebind();
    for _ in 0..32 { editor.state.step_play_frame(&mut editor.app); }
    assert_eq!(editor.runtime().focused_entity(), listening);
}

#[test]
fn game_canvas_drag_escape_suppresses_release_and_accepts_first_click() {
    use me_ui_bridge::{CanvasDragCapture, MOUSE_POINTER_ID};
    let mut editor = Editor::new();
    editor.app.world.entity_mut(editor.confirm).insert(me_scene::UiDragSource { drag_threshold_px: Some(6.0), ..Default::default() });
    let [x, y] = editor.point(editor.confirm);
    editor.mouse([x, y], ElementState::Pressed);
    editor.controls.handle_cursor_moved(x + 20.0, y, Some(&editor.tree), &mut editor.state, &mut editor.app);
    editor.flush();
    assert_eq!(editor.runtime().canvas_drag_status(MOUSE_POINTER_ID).capture, CanvasDragCapture::DragCapture);

    editor.key(NativeKey::Escape, None);
    editor.flush();
    assert_eq!(editor.runtime().canvas_drag_status(MOUSE_POINTER_ID).capture, CanvasDragCapture::SuppressedUntilRelease);
    editor.mouse([x, y], ElementState::Released);
    editor.flush();
    assert_eq!(editor.runtime().click_count(editor.confirm), 0);
    editor.click([x, y]);
    editor.flush();
    assert_eq!(editor.runtime().click_count(editor.confirm), 1);
}

#[test]
fn game_canvas_focus_feedback_uses_capture_tokens_and_an_optional_stats_row() {
    let mut editor = Editor::new();
    editor.click(editor.point(editor.confirm));
    editor.flush();
    let build = |editor: &mut Editor| {
        let mut tree = UiTree::new();
        let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, 640.0, 360.0);
        tree.set_root(pane);
        tree.compute_layout(640.0, 360.0);
        tree
    };
    editor.state.game_show_stats = false;
    let tree = build(&mut editor);
    let (_, outline) = tree.iter().find(|(_, node)| node.name == "game_view::capture").unwrap();
    assert_eq!(outline.style.border_width, 1.5);
    assert_eq!(outline.style.corner_radius, 0.0);
    assert_eq!(outline.style.border_color, crate::theme_ext::pk::PINK);
    assert_eq!(tree.get(outline.parent.unwrap()).unwrap().name, "game_view");
    assert!(find_named_rect(&tree, "GameStats::focus").is_none());

    editor.state.game_show_stats = true;
    let tree = build(&mut editor);
    let (_, row) = tree.iter().find(|(_, node)| node.name == "GameStats::focus").unwrap();
    assert!(row.computed_rect.width > 0.0 && row.computed_rect.height > 0.0);
    assert!(matches!(&row.kind, WidgetKind::Label { text, .. } if text == "Focus: Confirm (Selected)"));
    let focus_point = [row.computed_rect.x + 1.0, row.computed_rect.y + 1.0];
    assert!(crate::game_input::game_stats_hit(&tree, focus_point));
    assert!(!crate::game_input::game_view_hit(&tree, focus_point));

    editor.state.toggle_pause();
    assert!(find_named_rect(&build(&mut editor), "game_view::capture").is_none());
}

#[test]
fn game_canvas_wheel_and_drag_use_physical_coords_without_scene_leak() {
    let mut editor = Editor::new();
    let [x, y] = editor.point(editor.list_item);
    editor.mouse([x, y], ElementState::Pressed);
    editor.mouse([x, y - 5.0], ElementState::Released);
    assert_eq!(editor.runtime().click_count(editor.list_item), 1);
    editor.mouse([x, y], ElementState::Pressed);
    editor.controls.handle_cursor_moved(x, y - 6.0, Some(&editor.tree), &mut editor.state, &mut editor.app);
    editor.state.flush_game_pointer(&mut editor.app);
    assert!(editor.runtime().active_scroll_drag(me_ui_bridge::MOUSE_POINTER_ID).is_some());
    editor.mouse([30.0, y], ElementState::Released);
    assert!(editor.runtime().active_scroll_drag(me_ui_bridge::MOUSE_POINTER_ID).is_none());
    assert_eq!(editor.runtime().click_count(editor.list_item), 1);

    let [x, y] = editor.point(editor.list_item);
    let before = editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position[1];
    let distance = editor.state.cam_distance;
    editor.controls.cursor_px = [x, y];
    editor.controls.handle_wheel(MouseScrollDelta::PixelDelta(PhysicalPosition::new(0.0, -36.0)), Some(&editor.tree), &mut editor.state, &mut editor.app);
    let after = editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position[1];
    assert!((before - after - 24.0 / 120.0).abs() < 0.001);
    assert_eq!(editor.state.cam_distance, distance);
    assert_eq!(editor.state.game_input.platform.scroll_delta, me_base::Vec2::ZERO);
    editor.controls.cursor_px = [30.0, 200.0];
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&editor.tree), &mut editor.state, &mut editor.app);
    assert_ne!(editor.state.cam_distance, distance);
    assert_eq!(editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position[1], after);
}

#[test]
fn game_canvas_ime_area_applies_black_bars_slot_offset_and_window_dpi() {
    use me_ecs::bevy_ecs::query::{Or, With};
    use me_render::{Camera3D, CameraClearFlags, CameraProjection, MeshRenderer, PixelPerfectCamera2D};
    use me_scene::{CanvasRenderMode, RuntimeCanvasCameraBinding};

    let mut editor = Editor::new();
    let world = &mut editor.app.world;
    let default_scene = world.query_filtered::<Entity, Or<(With<Camera3D>, With<MeshRenderer>)>>().iter(world).collect::<Vec<_>>();
    for entity in default_scene { world.entity_mut(entity).remove::<(Camera3D, MeshRenderer)>(); }
    let camera = world.spawn((
        Camera3D { projection: CameraProjection::Orthographic, clear_flags: CameraClearFlags::SolidColor,
            pixel_perfect_2d: Some(PixelPerfectCamera2D::default()), ..Default::default() },
        me_ecs::LocalTransform::IDENTITY, me_ecs::WorldTransform::IDENTITY,
    )).id();
    let root = world.get::<ParentEntity>(editor.field).unwrap().0;
    let mut canvas = world.get_mut::<UiCanvas>(root).unwrap();
    canvas.render_mode = CanvasRenderMode::ScreenSpaceCamera;
    canvas.camera_binding = RuntimeCanvasCameraBinding::bind(camera);
    world.entity_mut(editor.field).insert(RectTransform { anchor_min: [0.0, 1.0], anchor_max: [0.0, 1.0], pivot: [0.0, 1.0], size_delta: [80.0, 32.0], ..Default::default() });
    world.get_mut::<UiInputField>(editor.field).unwrap().text_entity = RuntimeCanvasEntityBinding::Unassigned;

    let slot = find_named_rect(&editor.tree, "game_view").unwrap();
    editor.state.sync_game_slot(&mut editor.app, slot);
    let view = editor.runtime().frame().view().unwrap();
    let [width, height] = view.viewport.target_size;
    let [left, top] = [(width - 320) / 2, (height - 180) / 2];
    assert_eq!(view.camera.unwrap().visible_rect, [left, top, 320, 180]);
    let [sx, sy] = [slot.width / width as f32, slot.height / height as f32];
    let [x, y] = [slot.x + left as f32 * sx, slot.y + top as f32 * sy];
    editor.click([slot.x + 10.0, slot.y + 70.0]);
    assert_eq!(editor.runtime().focused_input(), None);
    editor.click([slot.x + 60.0, slot.y + 70.0]);
    for dpi in [1.0, 1.5, 2.0] {
        editor.app.world.resource_mut::<crate::game_input::GameViewportMetrics>().dpi_scale = dpi;
        editor.state.sync_game_slot(&mut editor.app, slot);
        let request = editor.runtime().nav_ime_request(&editor.app.world);
        assert!(request.allowed);
        let area = request.cursor_area_px.unwrap();
        let width = 2.0 * dpi * sx;
        let height = 32.0 * dpi * sy;
        for (actual, expected) in area.into_iter().zip([x, y, width, height]) {
            assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
        }
        let dpi = f64::from(dpi);
        let (position, size) = logical_candidate_area(area, dpi);
        assert!((position[0] * dpi - f64::from(x)).abs() < 0.001);
        assert!((position[1] * dpi - f64::from(y)).abs() < 0.001);
        assert!((size[0] - (f64::from(width) / dpi).max(2.0)).abs() < 0.001);
        assert!((size[1] - (f64::from(height) / dpi).max(16.0)).abs() < 0.001);
    }
}

#[test]
fn stop_delivers_open_dropdown_close_once_without_value_change() {
    let mut editor = Editor::new();
    let canvas = editor.app.world.get::<ParentEntity>(editor.field).unwrap().0;
    let dropdown = editor.app.world.spawn((
        ParentEntity(canvas),
        me_scene::SceneName("StopDropdown".into()),
        RectTransform { anchored_position: [0.0, 12.0], size_delta: [100.0, 24.0], ..Default::default() },
        UiImage::default(),
        me_scene::UiDropdown {
            options: vec![me_scene::DropdownOption { text: "Choice".into(), ..Default::default() }],
            ..Default::default()
        },
    )).id();
    let slot = find_named_rect(&editor.tree, "game_view").unwrap();
    editor.state.sync_game_slot(&mut editor.app, slot);
    editor.click(editor.point(dropdown));
    assert_eq!(editor.runtime().open_dropdown().unwrap().host.entity, dropdown);

    let start = editor.state.console_logs.len();
    editor.state.exit_play_mode(&mut editor.app);
    let receipts = |editor: &Editor| editor.state.console_logs.iter().skip(start)
        .filter(|log| log.message.starts_with("Canvas popup:") || log.message.starts_with("Canvas dropdown:"))
        .map(|log| log.message.clone()).collect::<Vec<_>>();
    let expected = [r#"Canvas popup: entity="StopDropdown" state=Closed visible_items=0 scroll=0.0"#];
    assert_eq!(receipts(&editor), expected);
    assert!(editor.runtime().open_dropdown().is_none());
    editor.state.log_canvas_diagnostics(&mut editor.app);
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(receipts(&editor), expected);
}

#[test]
fn game_capture_routes_first_buttons_and_repeated_letterbox_presses() {
    let mut editor = Editor::new();
    editor.state.game_aspect = crate::state::GameAspect::Fixed([640, 360]);
    let mut tree = UiTree::new();
    let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut editor.app, &editor.state, 480.0, 550.0);
    tree.set_root(pane);
    tree.compute_layout(480.0, 550.0);
    let slot = find_named_rect(&tree, "game_view").unwrap();
    editor.state.sync_game_slot(&mut editor.app, slot);
    let inside = [slot.x + 3.0, slot.y + slot.height - 3.0];
    let bar = [inside[0], slot.y - 3.0];
    assert_eq!(crate::controls_ctx::hover_name(&tree, bar[0], bar[1]), "GameViewportStage");
    editor.tree = tree;
    let button = |editor: &mut Editor, point, button, edge: ElementState| {
        editor.controls.cursor_px = point;
        editor.state.track_uncaptured_game_mouse(&mut editor.app, &editor.tree, point, button, edge.is_pressed());
        editor.controls.handle_mouse_button(button, edge, &editor.tree, &mut editor.state, &mut editor.app, None);
        editor.state.flush_game_pointer(&mut editor.app);
    };
    editor.state.context_pos = [9.0, 12.0];
    for (native, game) in [(MouseButton::Right, GameMouseButton::Right), (MouseButton::Middle, GameMouseButton::Middle)] {
        button(&mut editor, inside, native, ElementState::Pressed);
        assert!(!editor.state.game_capture_owned());
        assert!(!editor.state.game_input.platform.is_mouse_down(game));
        button(&mut editor, inside, native, ElementState::Released);
        assert_eq!(editor.state.context_pos, [9.0, 12.0]);
    }
    button(&mut editor, inside, MouseButton::Left, ElementState::Pressed);
    assert!(editor.state.game_captured());
    assert!(editor.state.game_input.platform.is_mouse_down(GameMouseButton::Left));
    button(&mut editor, inside, MouseButton::Left, ElementState::Released);
    for native in [MouseButton::Right, MouseButton::Left, MouseButton::Middle] {
        button(&mut editor, bar, native, ElementState::Pressed);
        button(&mut editor, bar, native, ElementState::Released);
        assert!(!editor.state.game_capture_owned());
        assert_eq!(editor.state.context_pos, [9.0, 12.0]);
        assert_eq!(editor.state.game_input.platform.mouse_buttons_down().count(), 0);
    }
    button(&mut editor, inside, MouseButton::Left, ElementState::Pressed);
    assert!(editor.state.game_input.platform.is_mouse_just_pressed(GameMouseButton::Left));
    assert_eq!(editor.state.game_input.platform.cursor_delta, me_base::Vec2::ZERO);
    button(&mut editor, inside, MouseButton::Left, ElementState::Released);
    // The native event queue can still see the previous tree after a tab shortcut.
    editor.controls.modifiers = ModifiersState::CONTROL;
    editor.key(NativeKey::Digit1, None);
    editor.controls.modifiers = ModifiersState::empty();
    assert!(!editor.state.dock.is_tab_active("game_view"));
    button(&mut editor, inside, MouseButton::Left, ElementState::Pressed);
    assert_eq!(editor.state.focus_panel, crate::state::FocusPanel::Scene);
    assert!(!editor.state.game_capture_owned());
}

#[test]
fn game_wheel_shift_horizontal_and_unhandled_native_units() {
    let mut editor = Editor::new();
    let slot = find_named_rect(&editor.tree, "game_view").unwrap();
    let content = editor.app.world.get::<ParentEntity>(editor.list_item).unwrap().0;
    editor.app.world.get_mut::<RectTransform>(content).unwrap().size_delta[0] = 320.0;
    {
        let mut scroll = editor.app.world.get_mut::<ScrollRect>(editor.scroll).unwrap();
        scroll.horizontal = true;
        scroll.vertical = false;
    }
    editor.state.sync_game_slot(&mut editor.app, slot);
    let blank = [slot.x + 3.0, slot.y + slot.height - 3.0];
    editor.click(blank);
    editor.flush();
    let distance = editor.state.cam_distance;
    editor.controls.modifiers = ModifiersState::SHIFT;
    editor.controls.cursor_px = editor.point(editor.list_item);
    let before = editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position;
    editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&editor.tree), &mut editor.state, &mut editor.app);
    editor.flush();
    let after = editor.runtime().scroll_status(&editor.app.world, editor.scroll).unwrap().normalized_position;
    assert!(after[0] > before[0]);
    assert_eq!(after[1], before[1]);
    assert_eq!(editor.app.world.resource::<GameInputState>().0.scroll_delta, me_base::Vec2::ZERO);

    editor.controls.cursor_px = blank;
    for (delta, expected) in [
        (MouseScrollDelta::LineDelta(-0.75, 1.25), [-0.75, 1.25]),
        (MouseScrollDelta::PixelDelta(PhysicalPosition::new(17.5, -49.25)), [17.5, -49.25]),
    ] {
        editor.controls.handle_wheel(delta, Some(&editor.tree), &mut editor.state, &mut editor.app);
        editor.flush();
        assert_eq!(editor.app.world.resource::<GameInputState>().0.scroll_delta.to_array(), expected);
    }
    editor.flush();
    assert_eq!(editor.app.world.resource::<GameInputState>().0.scroll_delta, me_base::Vec2::ZERO);
    assert_eq!(editor.state.cam_distance, distance);
}

#[test]
fn game_focus_loss_and_zero_slot_discard_held_controls_before_recapture() {
    let mut editor = Editor::new();
    let slot = find_named_rect(&editor.tree, "game_view").unwrap();
    let blank = [slot.x + 3.0, slot.y + slot.height - 3.0];
    for window_loss in [true, false] {
        editor.mouse(blank, ElementState::Pressed);
        editor.key_edge(NativeKey::KeyW, true, Some("w"));
        editor.key_edge(NativeKey::KeyA, true, Some("a"));
        let mut pad = GamepadState::default();
        pad.update([GamepadButton::West].into_iter().collect(), me_base::Vec2::ZERO);
        editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(GamepadId(3), pad)], None);
        let snapshot = editor.app.world.resource::<GameInputState>();
        assert!(snapshot.0.is_key_down(KeyCode::A) && snapshot.0.is_key_down(KeyCode::W));
        assert!(snapshot.1[0].1.just_pressed.contains(GamepadButton::West));
        let last_valid = editor.state.last_valid_game_slot;
        if window_loss {
            editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app);
            editor.mouse(blank, ElementState::Pressed);
            assert!(!editor.state.game_capture_owned());
            editor.state.game_window_focus(&mut editor.app, true);
        } else {
            editor.state.sync_game_slot(&mut editor.app, me_ui::UiRect::default());
            let distance = editor.state.cam_distance;
            editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, -2.0), None, &mut editor.state, &mut editor.app);
            assert_eq!(editor.state.cam_distance, distance);
            assert_eq!(editor.state.last_valid_game_slot, last_valid);
            editor.state.sync_game_slot(&mut editor.app, slot);
        }
        assert!(!editor.state.game_capture_owned());
        let snapshot = editor.app.world.resource::<GameInputState>();
        assert_eq!(snapshot.0.keys_down().count(), 0);
        assert_eq!(snapshot.0.mouse_buttons_down().count(), 0);
        assert!(snapshot.1.is_empty());
        editor.mouse(blank, ElementState::Released);
        editor.click(blank);
        editor.key_edge(NativeKey::KeyW, false, None);
        editor.key_edge(NativeKey::KeyA, false, None);
        editor.flush();
        let snapshot = editor.app.world.resource::<GameInputState>();
        assert_eq!(snapshot.0.keys_just_pressed().count(), 0);
        assert_eq!(snapshot.0.keys_just_released().count(), 0);
        assert!(snapshot.0.is_mouse_just_pressed(GameMouseButton::Left));
    }
}

#[test]
fn game_focus_loss_drops_script_frame_and_fixed_edges_on_same_frame_recapture() {
    use me_script::{ScriptComponents, ScriptHost, ScriptSessionOptions, ScriptSlot};
    let artifacts = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/editor-wave2/game-focus");
    std::fs::create_dir_all(&artifacts).unwrap();
    let stage = me_project::StagingDir::new(&artifacts).unwrap();
    std::fs::create_dir(stage.path().join("assets")).unwrap();
    std::fs::write(stage.path().join("assets/probe.js"), r#"
        export default {
            onFixedUpdate(ctx) { ctx.log.info("probe/fixed/" + ctx.getInput().keysPressed.join(",")); },
            onUpdate(ctx) { ctx.log.info("probe/frame/" + ctx.getInput().keysPressed.join(",")); }
        };
    "#).unwrap();
    let mut editor = Editor::new();
    editor.app.world.spawn(ScriptComponents::from_slots(vec![ScriptSlot {
        slot_id: 1, enabled: true, script_path: "assets/probe.js".into(), ..Default::default()
    }], 2));
    me_script::begin_play_session(&mut editor.app.world, ScriptSessionOptions::editor(stage.path(), None)).unwrap();
    let slot = find_named_rect(&editor.tree, "game_view").unwrap();
    let blank = [slot.x + 3.0, slot.y + slot.height - 3.0];
    for lose_capture in [false, true] {
        editor.click(blank);
        editor.key(NativeKey::KeyW, None);
        editor.flush();
        if lose_capture {
            editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app);
            editor.state.game_window_focus(&mut editor.app, true);
            editor.click(blank);
            editor.flush();
        }
        me_script::script_fixed_update_system(&mut editor.app.world);
        me_script::script_update_system(&mut editor.app.world);
        let logs: Vec<_> = editor.app.world.non_send_mut::<ScriptHost>().drain_logs().into_iter()
            .map(|log| log.message).filter(|message| message.starts_with("probe/")).collect();
        let expected = if lose_capture { ["probe/fixed/", "probe/frame/"] } else { ["probe/fixed/W", "probe/frame/W"] };
        assert_eq!(logs, expected);
    }
    me_script::end_play_session(&mut editor.app.world);
}
