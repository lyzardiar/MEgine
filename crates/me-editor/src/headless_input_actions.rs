//! Windowless acceptance through Editor Play, Game capture, Canvas and scripts.

use crate::controls::EditorInputController;
use crate::keyboard::EditorKeyInput;
use crate::state::{EditorState, FocusPanel};
use me_app::App;
use me_platform::{KeyCode, Modifiers};
use me_platform::action_model::{INPUT_ACTIONS_PATH, INPUT_OVERRIDES_PATH, UserInputOverrides};
use me_script::ScriptActionState;
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use me_ui_bridge::canvas_replay::{ActionObservation, CanvasEvent, ImeEvent, KeyPhase, load_action_acceptance};
use me_ui_bridge::{CanvasRuntime, PointerAction};
use std::{fs, path::Path};
use winit::{event::{ElementState, Ime, MouseButton}, keyboard::{KeyCode as NativeKey, ModifiersState}};

const PACK: &str = "assets/input-action-bindings";
const SCENE: &str = "assets/input-action-bindings/scenes/ActionArena.mscene.ron";
const LEGACY_PACK: &str = "assets/canvas-2d-mvp";
const LEGACY_SCENE: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";
const JUMP: &str = "Gameplay/Jump";
const SLOT: UiRect = UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 };
type VerifyResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<VerifyResult> {
    let index = args.iter().position(|arg| arg == "--verify-input-actions")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-input-actions requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--verify-input-actions requires an output directory")?;
        verify(Path::new(output))
    })())
}

fn verify(output: &Path) -> VerifyResult {
    let source = Path::new(PACK);
    let frames = load_action_acceptance(&source.join("repros/action-truth.ron"))?;
    let ids: Vec<_> = frames.iter().flat_map(|frame| frame.checks.iter().map(|check| check.id.as_str())).collect();
    require(ids == (1..=18).map(|frame| format!("F{frame:02}")).collect::<Vec<_>>(), "Expected fixed F01 through F18 checkpoints")?;
    let source_baseline = source.join(INPUT_ACTIONS_PATH);
    let baseline = fs::read(&source_baseline)?;
    let run = output.join(format!("run-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    let checks = [
        crate::state::input_actions_editor::checks::iab_01(&run.join("iab-01"))?,
        crate::state::input_actions_editor::checks::iab_12(&run.join("iab-12"))?,
    ];
    fs::write(run.join("editor-authoring.txt"), checks.join("\n"))?;
    for check in checks { println!("{check}"); }
    let project = run.join("project");
    crate::headless_canvas::copy_fixture(source, &project.join(PACK))?;
    crate::headless_canvas::copy_fixture(Path::new(LEGACY_PACK), &project.join(LEGACY_PACK))?;
    let config = project.join(INPUT_ACTIONS_PATH);
    fs::create_dir_all(config.parent().ok_or("Missing fixture config directory")?)?;
    fs::write(&config, &baseline)?;
    let overrides = run.join("input_overrides.ron");
    let mut editor = Replay::new(&project);
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    let dirty = editor.state.scene_dirty;
    editor.state.game_input.actions.override_path = Some(overrides.clone());
    editor.play();
    editor.capture_without_action()?;
    for frame in frames {
        for event in frame.input { editor.event(event)?; }
        editor.tick()?;
        for check in frame.checks {
            let evaluator = editor.action_state()?.evaluator();
            let actual = ActionObservation::read(evaluator, check.binding_slots());
            check.assert_matches(&actual)?;
            editor.check_script_events(&check.id, &actual.action_events)?;
            match check.id.as_str() {
                "F01" => editor.check_indicator([0.0, 1.0, 0.0, 1.0])?,
                "F07" | "F08" => editor.check_counts(u64::from(check.id == "F08"), 1)?,
                "F11" => {
                    let chat = editor.entity("ChatInput")?;
                    let field = editor.app.world.get::<me_scene::UiInputField>(chat).ok_or("Missing ChatInput field")?;
                    require(field.text.contains(" 你好") && editor.app.world.resource::<CanvasRuntime>().focused_input().is_none(), "F11 text commit or Escape failed")?;
                }
                "F13" => editor.check_indicator([1.0, 1.0, 0.0, 1.0])?,
                "F14" => editor.check_text("Txt_RebindState", "Canceled")?,
                "F15" => editor.check_text("Txt_RebindState", "Conflict - Gameplay/Interact")?,
                "F16" => {
                    editor.check_text("Txt_JumpBinding", "K")?;
                    editor.check_text("Txt_RebindState", "Completed")?;
                    let saved: UserInputOverrides = ron::from_str(&fs::read_to_string(&overrides)?)?;
                    require(saved.overrides.len() == 1, "F16 did not save the rebind override")?;
                    fs::copy(&overrides, run.join("input_overrides-f16.ron"))?;
                }
                "F18" => {
                    editor.check_text("Txt_JumpBinding", "Space")?;
                    let saved: UserInputOverrides = ron::from_str(&fs::read_to_string(&overrides)?)?;
                    require(saved.overrides.is_empty(), "F18 retained an override after reset")?;
                }
                _ => {}
            }
            println!("Canvas checkpoint {} PASS", check.id);
        }
    }
    editor.stop(dirty)?;
    editor.play();
    editor.capture_without_action()?;
    editor.click([330.0, 190.0]);
    editor.key(KeyCode::E, KeyPhase::Tap, Modifiers::default())?;
    editor.tick()?;
    let evaluator = editor.action_state()?.evaluator();
    require(evaluator.binding_label(JUMP, 0).as_deref() == Some("E") && evaluator.binding_label("Gameplay/Interact", 0).as_deref() == Some("Space"), "RB-SWAP did not exchange both slots")?;
    require(!project.join(INPUT_OVERRIDES_PATH).exists(), "Play wrote a user override outside the explicit verification path")?;
    editor.stop(dirty)?;
    editor.state.scene_dirty = true;
    editor.play();
    require(editor.action_state()?.evaluator().binding_label(JUMP, 0).as_deref() == Some("Space"), "Play did not reset the runtime rebind")?;
    editor.verify_host()?;
    editor.stop(true)?;
    require(fs::read(config)? == baseline && fs::read(source_baseline)? == baseline, "Play modified InputActions.ron")?;
    let legacy = run.join("legacy");
    crate::headless_canvas::copy_fixture(Path::new(LEGACY_PACK), &legacy.join(LEGACY_PACK))?;
    let mut old = Replay::new(&legacy);
    old.state.open_scene_document(Path::new(LEGACY_SCENE), &mut old.app)?;
    old.play();
    require(old.action_state()?.evaluator().binding_label(JUMP, 0).as_deref() == Some("Space"), "Missing-config Play did not use built-in actions")?;
    let counter = old.entity("Status_CounterText")?;
    let before_click = old.app.world.get::<me_scene::UiText>(counter).ok_or("Missing legacy counter")?.text.clone();
    old.click([640.0, 666.0]);
    old.tick()?;
    require(old.app.world.get::<me_scene::UiText>(counter).is_some_and(|text| text.text != before_click), "Legacy Canvas click did not update the counter")?;
    old.stop(false)?;
    require(!legacy.join("ProjectSettings").exists(), "Missing-config Play wrote ProjectSettings")?;
    println!("Canvas checkpoint RB-SWAP PASS");
    println!("Canvas checkpoint PLAY-STOP PASS");
    println!("Canvas checkpoint HOST-CAPTURE PASS");
    println!("Canvas checkpoint HOST-SHORTCUTS PASS");
    println!("Canvas checkpoint RB-LEGACY PASS");
    println!("Editor input action evidence {}", run.display());
    Ok(())
}

struct Replay {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    tree: UiTree,
    focused: bool,
}

impl Replay {
    fn new(project: &Path) -> Self {
        let mut tree = UiTree::new();
        let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
            UiStyle { width: Some(SLOT.width), height: Some(SLOT.height), ..Default::default() });
        tree.set_root(root);
        tree.compute_layout(SLOT.width, SLOT.height);
        let mut app = crate::build_editor_app(true);
        app.tick_edit_only();
        let state = EditorState::for_project(project.to_owned(), project.join("assets"));
        Self { app, state, controls: EditorInputController::default(), tree, focused: false }
    }

    fn play(&mut self) {
        self.state.enter_play_mode(&mut self.app);
        self.focus(true);
        self.state.sync_game_slot(&mut self.app, SLOT);
    }

    fn stop(&mut self, dirty: bool) -> VerifyResult {
        self.state.exit_play_mode(&mut self.app);
        require(!self.state.game_input.captured && !self.app.world.contains_resource::<ScriptActionState>()
            && self.state.scene_dirty == dirty, "Stop did not restore scene_dirty or clear Game input state")
    }

    fn action_state(&self) -> VerifyResult<&ScriptActionState> {
        self.app.world.get_resource::<ScriptActionState>().ok_or_else(|| "Missing ScriptActionState during Play".into())
    }

    fn focus(&mut self, focused: bool) {
        self.state.game_window_focus(&mut self.app, focused);
        self.focused = focused;
    }

    fn capture_without_action(&mut self) -> VerifyResult {
        self.click([200.0, 62.0]);
        self.key(KeyCode::Escape, KeyPhase::Tap, Modifiers::default())?;
        self.tick()?;
        require(self.state.game_captured(), "Game capture was not acquired")
    }

    fn click(&mut self, position: [f32; 2]) {
        self.pointer(MouseButton::Left, true, position);
        self.pointer(MouseButton::Left, false, position);
    }

    fn pointer(&mut self, button: MouseButton, down: bool, position: [f32; 2]) {
        self.controls.cursor_px = position;
        let phase = if down { ElementState::Pressed } else { ElementState::Released };
        self.state.track_uncaptured_game_mouse(&mut self.app, &self.tree, position, button, down);
        self.controls.handle_mouse_button(button, phase, &self.tree, &mut self.state, &mut self.app, None);
        self.state.sync_replay_ime(&mut self.app);
    }

    fn key(&mut self, key: KeyCode, phase: KeyPhase, modifiers: Modifiers) -> VerifyResult {
        let native = match key {
            KeyCode::Space => NativeKey::Space, KeyCode::D => NativeKey::KeyD, KeyCode::E => NativeKey::KeyE,
            KeyCode::K => NativeKey::KeyK, KeyCode::Escape => NativeKey::Escape, KeyCode::ShiftLeft => NativeKey::ShiftLeft,
            KeyCode::P => NativeKey::KeyP, KeyCode::Digit1 => NativeKey::Digit1, KeyCode::Digit2 => NativeKey::Digit2,
            KeyCode::Digit3 => NativeKey::Digit3, KeyCode::Digit4 => NativeKey::Digit4, KeyCode::Digit5 => NativeKey::Digit5,
            KeyCode::Digit8 => NativeKey::Digit8,
            _ => return Err(format!("Unsupported fixture key {key:?}").into()),
        };
        self.controls.modifiers = native_modifiers(modifiers);
        let mut edge = |pressed, repeat| self.controls.route_key(EditorKeyInput { code: Some(native), pressed, repeat, text: None }, &mut self.state, &mut self.app, None);
        match phase {
            KeyPhase::Tap => { edge(true, false); edge(false, false); }
            KeyPhase::Down => edge(true, false),
            KeyPhase::Repeat => edge(true, true),
            KeyPhase::Up => edge(false, false),
        }
        Ok(())
    }

    fn event(&mut self, event: CanvasEvent) -> VerifyResult {
        match event {
            CanvasEvent::Pointer(action, Some(position)) => {
                if !self.focused { self.focus(true); }
                match action {
                    PointerAction::Press(me_platform::MouseButton::Left) => self.pointer(MouseButton::Left, true, position),
                    PointerAction::Release(me_platform::MouseButton::Left) => self.pointer(MouseButton::Left, false, position),
                    _ => return Err("Unsupported fixture pointer event".into()),
                }
            }
            CanvasEvent::Key { key, phase, modifiers } => self.key(key, phase, modifiers)?,
            CanvasEvent::Modifiers(modifiers) => {
                self.controls.modifiers = native_modifiers(modifiers);
                self.state.game_modifiers(&mut self.app, modifiers);
            }
            CanvasEvent::Text(text) => self.controls.route_key(EditorKeyInput { code: None, pressed: true, repeat: false, text: Some(&text) }, &mut self.state, &mut self.app, None),
            CanvasEvent::Ime(event) => {
                self.state.sync_replay_ime(&mut self.app);
                let ime = match event {
                    ImeEvent::Preedit(text, cursor) => Ime::Preedit(text, cursor),
                    ImeEvent::Commit(text) => Ime::Commit(text),
                    ImeEvent::Disabled => Ime::Disabled,
                };
                self.state.route_native_ime(&mut self.app, ime);
            }
            CanvasEvent::FocusLost => self.focus(false),
            CanvasEvent::FocusGained => self.focus(true),
            _ => return Err("Unsupported input action fixture event".into()),
        }
        Ok(())
    }

    fn tick(&mut self) -> VerifyResult {
        let dt = self.app.world.resource::<me_app::Time>().fixed_dt;
        self.state.flush_game_input_frame(&mut self.app, dt, &[], None);
        if self.state.game_live() { self.app.tick(dt); }
        crate::game_actions::flush_save(&mut self.app)?;
        Ok(())
    }

    fn entity(&mut self, name: &str) -> VerifyResult<me_ecs::Entity> {
        let world = &mut self.app.world;
        world.query::<(me_ecs::Entity, &me_scene::SceneName)>().iter(world)
            .find_map(|(entity, scene_name)| (scene_name.0 == name).then_some(entity)).ok_or_else(|| format!("Missing fixture entity {name}").into())
    }

    fn check_text(&mut self, name: &str, expected: &str) -> VerifyResult {
        let entity = self.entity(name)?;
        let text = self.app.world.get::<me_scene::UiText>(entity).ok_or("Missing fixture UiText")?;
        require(text.text == expected, format!("{name} expected {expected:?}, got {:?}", text.text))
    }

    fn check_indicator(&mut self, expected: [f32; 4]) -> VerifyResult {
        let entity = self.entity("ActorIndicator")?;
        let color = self.app.world.get::<me_render::SpriteRenderer>(entity).ok_or("Missing indicator SpriteRenderer")?.color;
        require(color == expected, format!("ActorIndicator expected {expected:?}, got {color:?}"))
    }

    fn check_counts(&mut self, hud: u64, fire: u64) -> VerifyResult {
        let (counts, _) = self.script_report()?;
        require(counts["HudPing"].as_u64() == Some(hud) && counts["PrimaryFire"].as_u64() == Some(fire),
            format!("Fixture script counter mismatch: {counts}"))
    }

    fn check_script_events(&mut self, checkpoint: &str, expected: &[(String, String)]) -> VerifyResult {
        let (_, events) = self.script_report()?;
        require(events == expected, format!("{checkpoint} script reported {events:?}, expected {expected:?}"))
    }

    fn script_report(&mut self) -> VerifyResult<(serde_json::Value, Vec<(String, String)>)> {
        let entity = self.entity("Txt_EventCounters")?;
        let text = &self.app.world.get::<me_scene::UiText>(entity).ok_or("Missing event counter text")?.text;
        let mut values = serde_json::Deserializer::from_str(text).into_iter::<serde_json::Value>();
        let counts = values.next().ok_or("Missing script counter JSON")??;
        let events = serde_json::from_value(values.next().ok_or("Missing script event JSON")??)?;
        Ok((counts, events))
    }

    fn verify_host(&mut self) -> VerifyResult {
        let modifiers = Modifiers::default();
        self.capture_without_action()?;
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward] {
            self.pointer(button, true, [900.0, 360.0]);
            self.pointer(button, false, [900.0, 360.0]);
        }
        self.tick()?;
        let raw = &self.app.world.resource::<crate::game_input::GameInputState>().0;
        for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle, MouseButton::Back, MouseButton::Forward] {
            let game = crate::game_input::mouse_button(button).ok_or("Missing mouse mapping")?;
            require(raw.is_mouse_just_pressed(game) && raw.is_mouse_just_released(game), format!("Game lost {button:?} edges"))?;
        }
        self.key(KeyCode::Space, KeyPhase::Down, modifiers)?;
        self.tick()?;
        require(self.action_state()?.evaluator().state(JUMP).is_some_and(|jump| jump.is_pressed), "Jump did not latch before Pause")?;
        self.state.toggle_audio_pause(&mut self.app);
        self.tick()?;
        self.check_jump_cancel()?;
        self.tick()?;
        require(self.action_state()?.evaluator().events().is_empty(), "Pause repeated the cancellation edge")?;
        self.state.toggle_audio_pause(&mut self.app);
        self.key(KeyCode::Space, KeyPhase::Repeat, modifiers)?;
        self.tick()?;
        require(self.action_state()?.evaluator().events().is_empty(), "Resume restarted a held key")?;
        self.key(KeyCode::Space, KeyPhase::Up, modifiers)?;
        self.key(KeyCode::Space, KeyPhase::Down, modifiers)?;
        self.tick()?;
        require(self.action_state()?.evaluator().state(JUMP).is_some_and(|jump| jump.is_pressed), "A neutral release did not rearm Jump")?;
        self.state.release_game_input();
        self.tick()?;
        self.check_jump_cancel()?;
        self.capture_without_action()?;
        self.key(KeyCode::Space, KeyPhase::Repeat, modifiers)?;
        self.tick()?;
        require(self.action_state()?.evaluator().events().is_empty(), "Recapture restarted a held key")?;
        self.key(KeyCode::Space, KeyPhase::Up, modifiers)?;
        self.tick()?;
        require(self.action_state()?.evaluator().events().is_empty(), "Recapture published a release for a canceled key")?;

        let shift = Modifiers { shift: true, ..modifiers };
        self.click([200.0, 62.0]);
        let maximized = self.state.dock.maximized.is_some();
        self.key(KeyCode::Space, KeyPhase::Tap, shift)?;
        self.tick()?;
        require(self.state.dock.maximized.is_some() == maximized, "Shift+Space maximized Game during text editing")?;
        self.key(KeyCode::Escape, KeyPhase::Tap, modifiers)?;
        self.tick()?;
        self.click([130.0, 190.0]);
        self.key(KeyCode::Space, KeyPhase::Tap, shift)?;
        self.tick()?;
        require(self.state.dock.maximized.is_some() == maximized, "Shift+Space maximized Game during rebind")?;
        self.check_text("Txt_JumpBinding", "Shift + Space")?;

        let ctrl = Modifiers { ctrl: true, ..modifiers };
        for (key, panel) in [(KeyCode::Digit1, FocusPanel::Scene), (KeyCode::Digit2, FocusPanel::Game), (KeyCode::Digit3, FocusPanel::Inspector),
            (KeyCode::Digit4, FocusPanel::Hierarchy), (KeyCode::Digit5, FocusPanel::Project), (KeyCode::Digit8, FocusPanel::FrameDebugger)] {
            if !self.state.dock.is_tab_active("game_view") { self.key(KeyCode::Digit2, KeyPhase::Tap, ctrl)?; }
            self.capture_without_action()?;
            self.key(key, KeyPhase::Tap, ctrl)?;
            require(self.state.focus_panel == panel, format!("Ctrl+{key:?} was not reserved by Editor"))?;
        }
        self.key(KeyCode::P, KeyPhase::Tap, ctrl)?;
        require(!self.state.is_playing, "Ctrl+P did not stop Play")
    }

    fn check_jump_cancel(&self) -> VerifyResult {
        let state = self.action_state()?.evaluator().state(JUMP).ok_or("Missing Jump")?;
        require(state.just_canceled && !state.just_released && !state.is_pressed, format!("Expected Jump cancellation, got {state:?}"))
    }
}

fn native_modifiers(modifiers: Modifiers) -> ModifiersState {
    let mut native = ModifiersState::empty();
    native.set(ModifiersState::CONTROL, modifiers.ctrl);
    native.set(ModifiersState::SHIFT, modifiers.shift);
    native.set(ModifiersState::ALT, modifiers.alt);
    native.set(ModifiersState::SUPER, modifiers.super_key);
    native
}

fn require(condition: bool, message: impl Into<String>) -> VerifyResult {
    if condition { Ok(()) } else { Err(message.into().into()) }
}
