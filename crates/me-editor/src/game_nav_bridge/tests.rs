use super::*;
use crate::state::{ActiveModal, GameAspect};
use crate::workspace::find_rect;
use me_platform::action_model::{ConflictPolicy, INPUT_ACTIONS_PATH, InputActionAsset, InputBinding, InputTrigger};
use me_platform::action_rebind::{RebindCancelReason, RebindStatus};
use me_script::ScriptActionState;
use me_ui::{UiRect, UiTree};
use winit::event::{ElementState, MouseButton as NativeMouse, MouseScrollDelta};
use winit::keyboard::ModifiersState;

struct Editor {
    state: EditorState,
    app: App,
    controls: EditorInputController,
    tree: UiTree,
    slot: UiRect,
}

impl Editor {
    fn play(malformed: bool) -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/game-input").join(format!("{stamp}-{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        let path = root.join(INPUT_ACTIONS_PATH);
        InputActionAsset::builtin_default().save(&path).unwrap();
        if malformed { std::fs::write(path, b"invalid (").unwrap(); }
        let mut state = EditorState::for_project(root.clone(), root.join("assets"));
        let mut app = crate::build_editor_app(true);
        state.new_2d_scene(&mut app);
        state.game_aspect = GameAspect::Fixed([640, 360]);
        state.enter_play_mode(&mut app);
        state.game_window_focus(&mut app, true);
        let mut tree = UiTree::new();
        let pane = crate::viewport_tabs::build_game_pane(&mut tree, &mut app, &state, 640.0, 600.0);
        tree.set_root(pane);
        tree.compute_layout(640.0, 600.0);
        let slot = find_rect(&tree, "game_view").unwrap();
        state.sync_game_slot(&mut app, slot);
        Self { state, app, controls: Default::default(), tree, slot }
    }

    fn center(&self) -> [f32; 2] { [self.slot.x + self.slot.width * 0.5, self.slot.y + self.slot.height * 0.5] }

    fn mouse(&mut self, point: [f32; 2], button: NativeMouse, edge: ElementState) {
        self.controls.cursor_px = point;
        self.state.track_uncaptured_game_mouse(&mut self.app, &self.tree, point, button, edge.is_pressed());
        self.controls.handle_mouse_button(button, edge, &self.tree, &mut self.state, &mut self.app, None);
        self.state.flush_game_pointer(&mut self.app);
    }

    fn click(&mut self, point: [f32; 2], button: NativeMouse) {
        for edge in [ElementState::Pressed, ElementState::Released] { self.mouse(point, button, edge); }
    }

    fn key(&mut self, code: NativeKey, pressed: bool) {
        self.controls.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, &mut self.state, &mut self.app, None);
        self.state.flush_game_pointer(&mut self.app);
    }

    fn tap(&mut self, code: NativeKey) { self.key(code, true); self.key(code, false); }
    fn flush(&mut self) { self.state.flush_game_input(&mut self.app); }
    fn raw(&self) -> &InputState { &self.app.world.resource::<GameInputState>().0 }
    fn eval(&self) -> &me_platform::action_eval::ActionEvaluator { self.app.world.resource::<ScriptActionState>().evaluator() }

    fn command(&mut self, id: &str) {
        assert!(crate::control_actions::handle_unity_command(id, &mut self.state, &mut self.app, None));
    }

    fn settings_click(&mut self, id: &str) {
        self.tree = crate::workspace::layout_published_workspace(&mut self.app, &self.state, 1600.0, 1050.0);
        let rect = find_rect(&self.tree, id).unwrap_or_else(|| panic!("missing {id}"));
        let point = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        assert_eq!(crate::controls_ctx::hover_name(&self.tree, point[0], point[1]), id);
        self.click(point, NativeMouse::Left);
    }

    fn listen(&mut self) {
        self.app.world.resource_mut::<ScriptActionState>().evaluator_mut()
            .start_interactive_rebind("Gameplay/Jump", 0, ConflictPolicy::Reject, None).unwrap();
        assert!(self.eval().rebind_owns_input());
    }
}

#[test]
fn first_left_click_letterbox_and_raw_wheel_ownership() {
    let mut editor = Editor::play(false);
    let center = editor.center();
    let bar = [center[0], editor.slot.y - 8.0];
    for button in [NativeMouse::Right, NativeMouse::Middle] {
        editor.click(center, button);
        assert!(!editor.state.game_capture_owned());
    }
    let distance = editor.state.cam_distance;
    editor.click(center, NativeMouse::Left);
    editor.flush();
    assert!(editor.state.game_captured());
    assert!(editor.raw().is_mouse_just_pressed(MouseButton::Left) && editor.raw().is_mouse_just_released(MouseButton::Left));
    editor.controls.modifiers = ModifiersState::SHIFT;
    for (delta, expected) in [
        (MouseScrollDelta::LineDelta(-1.25, 3.5), [-1.25, 3.5]),
        (MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(8.0, -36.5)), [8.0, -36.5]),
    ] {
        editor.controls.handle_wheel(delta, Some(&editor.tree), &mut editor.state, &mut editor.app);
        editor.flush();
        assert_eq!(editor.raw().scroll_delta.to_array(), expected);
        assert_eq!(editor.state.cam_distance, distance);
        editor.flush();
        assert_eq!(editor.raw().scroll_delta.to_array(), [0.0; 2]);
    }
    editor.controls.modifiers = ModifiersState::empty();
    for _ in 0..2 {
        editor.click(bar, NativeMouse::Left);
        editor.flush();
        assert!(!editor.state.game_capture_owned());
        assert!(!editor.raw().is_mouse_just_pressed(MouseButton::Left));
    }
    editor.click(center, NativeMouse::Left);
    editor.flush();
    assert!(editor.raw().is_mouse_just_pressed(MouseButton::Left));
}

#[test]
fn listening_cancels_prior_raw_holds_and_escape_dismisses_only_conflict() {
    let mut editor = Editor::play(false);
    editor.mouse(editor.center(), NativeMouse::Left, ElementState::Pressed);
    editor.key(NativeKey::KeyW, true);
    editor.flush();
    assert!(editor.raw().is_key_down(KeyCode::W) && editor.raw().is_mouse_down(MouseButton::Left));
    assert!(editor.eval().state("Gameplay/MoveUp").unwrap().is_pressed);
    editor.listen();
    editor.key(NativeKey::KeyW, false);
    editor.mouse(editor.center(), NativeMouse::Left, ElementState::Released);
    editor.flush();
    assert!(!editor.raw().is_key_down(KeyCode::W) && !editor.raw().is_mouse_down(MouseButton::Left));
    assert!(!editor.raw().is_key_just_released(KeyCode::W) && !editor.raw().is_mouse_just_released(MouseButton::Left));
    editor.tap(NativeKey::KeyW);
    editor.flush();
    assert!(matches!(editor.eval().rebind_status(), RebindStatus::RejectedConflict { conflicting_action, .. } if conflicting_action == "Gameplay/MoveUp"));
    assert!(!editor.raw().is_key_just_pressed(KeyCode::W));
    editor.tap(NativeKey::Escape);
    editor.flush();
    assert_eq!(editor.eval().rebind_status(), &RebindStatus::Canceled { reason: RebindCancelReason::Escape });
    assert!(editor.state.game_captured());
    assert!(!editor.raw().is_key_just_pressed(KeyCode::Escape));
    editor.tap(NativeKey::Escape);
    editor.flush();
    assert!(!editor.state.game_capture_owned());
}

#[test]
fn failed_binding_load_uses_defaults_and_stop_reloads_repaired_asset() {
    let mut editor = Editor::play(true);
    let path = editor.state.project_root.join(INPUT_ACTIONS_PATH);
    editor.click(editor.center(), NativeMouse::Left);
    editor.listen();
    editor.tap(NativeKey::KeyW);
    editor.flush();
    assert!(editor.app.world.resource_mut::<ScriptActionState>().evaluator_mut().resolve_rebind_conflict(ConflictPolicy::UnbindExisting).unwrap());
    assert_eq!(editor.eval().effective_binding("Gameplay/MoveUp", 0), Some(InputBinding::UNBOUND));
    editor.key(NativeKey::KeyW, true);
    editor.flush();
    assert!(editor.eval().state("Gameplay/Jump").unwrap().is_pressed);
    editor.state.exit_play_mode(&mut editor.app);
    assert!(!editor.app.world.contains_resource::<ScriptActionState>());
    assert_eq!(std::fs::read(&path).unwrap(), b"invalid (");
    let mut asset = InputActionAsset::builtin_default();
    let repaired = InputBinding::new(InputTrigger::Key(KeyCode::Q));
    asset.maps[0].actions.iter_mut().find(|action| action.name == "Jump").unwrap().bindings[0] = repaired;
    // Ordinary authoring cannot silently replace an unreadable project asset.
    // Simulate a separate repair, then require Play to read it from disk.
    assert!(asset.save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"invalid (");
    let replacement = path.with_extension("repaired.ron");
    asset.save(&replacement).unwrap();
    std::fs::rename(replacement, &path).unwrap();
    assert_eq!(InputActionAsset::load(&path).unwrap(), asset);
    editor.state.enter_play_mode(&mut editor.app);
    assert_eq!(editor.eval().effective_binding("Gameplay/Jump", 0), Some(repaired));
    assert_eq!(editor.eval().effective_binding("Gameplay/MoveUp", 0), Some(InputBinding::new(InputTrigger::Key(KeyCode::W))));
    assert!(!editor.state.game_capture_owned() && editor.eval().pressed_actions().next().is_none());
}

#[test]
fn input_settings_takes_game_capture_and_replaces_runtime_conflict_only() {
    let mut editor = Editor::play(false);
    let path = editor.state.project_root.join(INPUT_ACTIONS_PATH);
    let baseline = std::fs::read(&path).unwrap();
    editor.click(editor.center(), NativeMouse::Left);
    editor.key(NativeKey::KeyW, true);
    editor.flush();
    assert!(editor.eval().state("Gameplay/MoveUp").unwrap().is_pressed);
    editor.command("OpenProjectSettingsBtn");
    editor.flush();
    assert_eq!(editor.state.active_modal, ActiveModal::ProjectSettings);
    assert!(!editor.state.game_input.captured && !editor.raw().is_key_down(KeyCode::W));
    assert!(!editor.eval().state("Gameplay/MoveUp").unwrap().is_pressed);
    editor.key(NativeKey::KeyW, false);
    editor.settings_click("SettingsCat_Input");
    editor.settings_click("MapRow_1");
    editor.settings_click("Btn_BindSlot_1_0_0");
    assert!(editor.state.input_actions.panel.borrow().is_listening());
    editor.tap(NativeKey::KeyI);
    editor.settings_click("Btn_ConflictReplace");
    assert_eq!(editor.eval().effective_binding("UI/Pause", 0), Some(InputBinding::new(InputTrigger::Key(KeyCode::I))));
    assert_eq!(editor.eval().effective_binding("UI/Inventory", 0), Some(InputBinding::UNBOUND));
    editor.command("CloseModalBtn");
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(!editor.state.game_capture_owned());
    editor.state.exit_play_mode(&mut editor.app);
    assert_eq!(std::fs::read(path).unwrap(), baseline);
    assert!(!editor.state.project_root.join(me_platform::action_model::INPUT_OVERRIDES_PATH).exists());
}

#[test]
fn focus_and_zero_slot_drop_key_and_gamepad_edges_before_recapture() {
    let mut editor = Editor::play(false);
    let mut pad = GamepadState::default();
    let id = GamepadId(1);
    for focus_loss in [true, false] {
        editor.click(editor.center(), NativeMouse::Left);
        editor.key(NativeKey::KeyW, true);
        editor.key(NativeKey::KeyA, true);
        pad.update([GamepadButton::West].into_iter().collect(), me_base::Vec2::ZERO);
        editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(id, pad)], None);
        assert!(editor.raw().is_key_down(KeyCode::W) && editor.raw().is_key_down(KeyCode::A));
        assert!(editor.app.world.resource::<GameInputState>().1[0].1.just_pressed.contains(GamepadButton::West));
        if focus_loss {
            editor.state.game_window_focus(&mut editor.app, false);
        } else {
            editor.state.sync_game_slot(&mut editor.app, UiRect::default());
        }
        assert!(!editor.state.game_input.captured && editor.raw().keys_down().next().is_none());
        assert!(editor.app.world.resource::<GameInputState>().1.is_empty());
        editor.key(NativeKey::KeyW, false);
        editor.key(NativeKey::KeyA, false);
        pad.begin_frame();
        pad.update(Default::default(), me_base::Vec2::ZERO);
        editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(id, pad)], None);
        pad.begin_frame();
        editor.state.game_window_focus(&mut editor.app, true);
        editor.state.sync_game_slot(&mut editor.app, editor.slot);
        editor.click(editor.center(), NativeMouse::Left);
        editor.state.flush_game_input_frame(&mut editor.app, 0.0, &[(id, pad)], None);
        assert!(editor.raw().keys_just_pressed().next().is_none() && editor.raw().keys_just_released().next().is_none());
        let restored = editor.app.world.resource::<GameInputState>().1[0].1;
        assert!(!restored.just_pressed.contains(GamepadButton::West) && !restored.just_released.contains(GamepadButton::West));
    }
}

#[test]
fn shift_wheel_routes_to_horizontal_scroll_rect_before_game_snapshot() {
    use me_ecs::ParentEntity;
    use me_scene::{CanvasScaleMode, CanvasScaler, RectMask2D, RectTransform, RuntimeCanvasEntityBinding, ScrollRect, UiButton, UiCanvas, UiImage};
    let mut editor = Editor::play(false);
    editor.click(editor.center(), NativeMouse::Left);
    let world = &mut editor.app.world;
    let root = world.spawn((UiCanvas::default(), CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let scroll = world.spawn((ParentEntity(root), RectTransform { size_delta: [120.0, 64.0], ..Default::default() }, RectMask2D::default())).id();
    let content = world.spawn((ParentEntity(scroll), RectTransform {
        anchor_min: [0.0, 0.5], anchor_max: [0.0, 0.5], pivot: [0.0, 0.5], size_delta: [260.0, 64.0], ..Default::default()
    })).id();
    let button = world.spawn((ParentEntity(content), RectTransform {
        anchor_min: [0.0, 0.5], anchor_max: [0.0, 0.5], anchored_position: [55.0, 0.0], size_delta: [70.0, 45.0], ..Default::default()
    }, UiImage::default(), UiButton::default())).id();
    world.entity_mut(scroll).insert(ScrollRect { content: RuntimeCanvasEntityBinding::bind(content), horizontal: true, vertical: false, ..Default::default() });
    editor.state.sync_game_slot(&mut editor.app, editor.slot);
    let frame = editor.app.world.resource::<CanvasRuntime>().frame();
    editor.controls.cursor_px = frame.view().unwrap().viewport.target_to_window(frame.project_local(button, [0.0; 2]).unwrap()).unwrap();
    let distance = editor.state.cam_distance;
    for shift in [false, true] {
        editor.controls.modifiers = if shift { ModifiersState::SHIFT } else { ModifiersState::empty() };
        editor.controls.handle_wheel(MouseScrollDelta::LineDelta(0.0, 1.0), Some(&editor.tree), &mut editor.state, &mut editor.app);
        editor.flush();
        let pos = editor.app.world.resource::<CanvasRuntime>().scroll_status(&editor.app.world, scroll).unwrap().normalized_position;
        let expected = if shift { 24.0 / 140.0 } else { 0.0 };
        assert!((pos[0] - expected).abs() < 0.001);
        assert_eq!(editor.raw().scroll_delta.to_array(), if shift { [0.0, 0.0] } else { [0.0, 1.0] });
        assert_eq!(editor.state.cam_distance, distance);
    }
}
