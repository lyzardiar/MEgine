//! Windowless acceptance through Editor Play, Game capture, Canvas and scripts.

mod feedback;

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
use serde_json::json;
use std::{fs, io::Write, path::Path};
use winit::{event::{ElementState, Ime, MouseButton}, keyboard::{KeyCode as NativeKey, ModifiersState}};

const PACK: &str = "assets/input-action-bindings";
const SCENE: &str = "assets/input-action-bindings/scenes/ActionArena.mscene.ron";
const LEGACY_PACK: &str = "assets/canvas-2d-mvp";
const LEGACY_SCENE: &str = "assets/canvas-2d-mvp/scenes/Main.mscene.ron";
const JUMP: &str = "Gameplay/Jump";
type VerifyResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub(crate) fn run_if_requested(args: &[String]) -> Option<VerifyResult> {
    let index = args.iter().position(|arg| arg == "--verify-input-actions")?;
    Some((|| {
        require(args.iter().any(|arg| arg == "--nographics"), "--verify-input-actions requires --nographics")?;
        let output = args.get(index + 1).filter(|arg| !arg.starts_with("--")).ok_or("--verify-input-actions requires an output directory")?.clone();
        let size = [dimension(args, "--width", 1280)?, dimension(args, "--height", 720)?];
        let capture = args.iter().any(|arg| arg == "--capture-input-actions-ui");
        let authoring_only = args.iter().any(|arg| arg == "--input-actions-authoring-only");
        std::thread::Builder::new().name("input-actions-verification".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(Path::new(&output), size, capture, authoring_only).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Input Actions verification panicked")?.map_err(Into::into)
    })())
}

fn dimension(args: &[String], flag: &str, default: u32) -> VerifyResult<u32> {
    let Some(index) = args.iter().position(|arg| arg == flag) else { return Ok(default); };
    args.get(index + 1).and_then(|value| value.parse().ok()).filter(|size| *size > 0)
        .ok_or_else(|| format!("{flag} requires a positive integer").into())
}

fn verify(output: &Path, size: [u32; 2], capture_ui: bool, authoring_only: bool) -> VerifyResult {
    let run = output.join(format!("run-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
    let checks = [
        ("IAB-01", crate::state::input_actions_editor::checks::iab_01(&run.join("iab-01"), capture_ui)),
        ("IAB-12", crate::state::input_actions_editor::checks::iab_12(&run.join("iab-12"), capture_ui)),
    ];
    let lines: Vec<_> = checks.iter().map(|(id, result)| match result {
        Ok(line) => line.clone(),
        Err(error) => format!("{id} FAIL {error}"),
    }).collect();
    let report = run.join("editor-authoring.txt");
    fs::write(&report, lines.join("\n"))?;
    for line in lines { println!("{line}"); }
    require(checks.iter().all(|(_, result)| result.is_ok()), format!("Authoring checks failed. See {}", report.display()))?;
    if authoring_only { return Ok(()); }

    let source = Path::new(PACK);
    let frames = load_action_acceptance(&source.join("repros/action-truth.ron"))?;
    let ids: Vec<_> = frames.iter().flat_map(|frame| frame.checks.iter().map(|check| check.id.as_str())).collect();
    require(ids == (1..=18).map(|frame| format!("F{frame:02}")).collect::<Vec<_>>(), "Expected fixed F01 through F18 checkpoints")?;
    let source_baseline = source.join(INPUT_ACTIONS_PATH);
    let baseline = fs::read(&source_baseline)?;
    let project = run.join("project");
    crate::headless_canvas::copy_fixture(source, &project.join(PACK))?;
    crate::headless_canvas::copy_fixture(Path::new(LEGACY_PACK), &project.join(LEGACY_PACK))?;
    let config = project.join(INPUT_ACTIONS_PATH);
    fs::create_dir_all(config.parent().ok_or("Missing fixture config directory")?)?;
    fs::write(&config, &baseline)?;
    let overrides = run.join("input_overrides.ron");
    let mut editor = Replay::new(&project, size);
    editor.state.open_scene_document(Path::new(SCENE), &mut editor.app)?;
    let dirty = editor.state.scene_dirty;
    editor.state.game_input.actions.override_path = Some(overrides.clone());
    editor.play();
    let mut report = fs::File::create(run.join("input-actions.jsonl"))?;
    let mut feedback = feedback::Run::new(&run, capture_ui)?;
    writeln!(report, "{}", editor.report_viewport()?)?;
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
                    let canvas = editor.app.world.resource::<CanvasRuntime>();
                    require(field.text.contains(" 你好") && canvas.focused_input().is_none() && canvas.focused_entity().is_none(), "F11 text commit or Escape failed")?;
                }
                "F13" => editor.check_indicator([1.0, 1.0, 0.0, 1.0])?,
                "F14" => {
                    editor.check_text("Txt_RebindState", "Canceled")?;
                    editor.check_text("Txt_RebindFeedback", "Rebind canceled — Kept 'Space'")?;
                    feedback.capture(&mut editor, "escape")?;
                }
                "F15" => {
                    editor.check_text("Txt_RebindState", "Conflict - Gameplay/Interact")?;
                    editor.check_active("InputConflictCard", true)?;
                    feedback.capture(&mut editor, "conflict")?;
                }
                "F16" => {
                    editor.check_text("Txt_JumpBinding", "K")?;
                    editor.check_text("Txt_RebindState", "Completed")?;
                    editor.check_active("Btn_RebindJump_Reject::completed", true)?;
                    editor.check_override(true)?;
                    feedback.capture(&mut editor, "completed")?;
                    let saved: UserInputOverrides = ron::from_str(&fs::read_to_string(&overrides)?)?;
                    require(saved.overrides.len() == 1, "F16 did not save the rebind override")?;
                    fs::copy(&overrides, run.join("input_overrides-f16.ron"))?;
                }
                "F18" => {
                    editor.check_text("Txt_JumpBinding", "Space")?;
                    editor.check_override(false)?;
                    feedback.capture(&mut editor, "restored")?;
                    let saved: UserInputOverrides = ron::from_str(&fs::read_to_string(&overrides)?)?;
                    require(saved.overrides.is_empty(), "F18 retained an override after reset")?;
                }
                _ => {}
            }
            writeln!(report, "{}", json!({"id": check.id, "action_events": actual.action_events, "pressed_actions": actual.pressed_actions}))?;
            println!("Canvas checkpoint {} PASS", check.id);
        }
    }
    feedback.exercise(&project, size)?;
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
    let mut old = Replay::new(&legacy, size);
    old.state.open_scene_document(Path::new(LEGACY_SCENE), &mut old.app)?;
    old.play();
    let legacy_viewport = old.report_viewport()?;
    require(old.action_state()?.evaluator().binding_label(JUMP, 0).as_deref() == Some("Space"), "Missing-config Play did not use built-in actions")?;
    let counter = old.entity("Status_CounterText")?;
    let sprite = old.entity("Sprite_Crate")?;
    let (before_click, before_order) = old.legacy_state(counter, sprite)?;
    let position = old.widget_center("BottomCenter_SwapBtn")?;
    old.click(position);
    old.tick()?;
    let (after_click, after_order) = old.legacy_state(counter, sprite)?;
    require(after_click != before_click && after_order == 10 && after_order != before_order, "Legacy Canvas click did not update the counter and flip sprite order")?;
    old.stop(false)?;
    require(!legacy.join("ProjectSettings").exists(), "Missing-config Play wrote ProjectSettings")?;
    writeln!(report, "{}", json!({"id": "RB-LEGACY", "viewport": legacy_viewport, "click": position,
        "counter_before": before_click, "counter_after": after_click, "sprite_order_before": before_order, "sprite_order_after": after_order,
        "scene_dirty": old.state.scene_dirty, "project_settings_created": false}))?;
    println!("Canvas checkpoint RB-SWAP PASS");
    println!("Canvas checkpoint PLAY-STOP PASS");
    println!("Canvas checkpoint HOST-CAPTURE PASS");
    println!("Canvas checkpoint HOST-SHORTCUTS PASS");
    println!("Canvas checkpoint RB-LEGACY PASS");
    println!("Editor input action evidence {}", run.display());
    Ok(())
}

pub(crate) struct Replay {
    pub(crate) app: App,
    pub(crate) state: EditorState,
    controls: EditorInputController,
    tree: UiTree,
    pub(crate) slot: UiRect,
    focused: bool,
}

impl Replay {
    pub(crate) fn new(project: &Path, size: [u32; 2]) -> Self {
        let [width, height] = size.map(|axis| axis as f32);
        let slot = UiRect { x: 0.0, y: 0.0, width, height };
        let mut tree = UiTree::new();
        let root = tree.spawn("game_view", WidgetKind::ViewportSlot { view_id: 2, title: "Game".into() },
            UiStyle { width: Some(width), height: Some(height), ..Default::default() });
        tree.set_root(root);
        tree.compute_layout(width, height);
        let mut app = crate::build_editor_app(true);
        app.tick_edit_only();
        let state = EditorState::for_project(project.to_owned(), project.join("assets"));
        Self { app, state, controls: EditorInputController::default(), tree, slot, focused: false }
    }

    pub(crate) fn play(&mut self) {
        self.state.enter_play_mode(&mut self.app);
        self.focus(true);
        self.state.sync_game_slot(&mut self.app, self.slot);
    }

    fn report_viewport(&self) -> VerifyResult<serde_json::Value> {
        let viewport = self.app.world.resource::<CanvasRuntime>().frame().view().ok_or("Missing live Canvas viewport")?.viewport;
        let slot = viewport.window_slot;
        require(slot == self.slot && viewport.is_valid(), format!("Requested Game slot {:?}, got Canvas viewport {viewport:?}", self.slot))?;
        Ok(json!({"window_slot": [slot.x, slot.y, slot.width, slot.height], "target_size": viewport.target_size, "dpi_scale": viewport.dpi_scale}))
    }

    fn widget_center(&mut self, name: &str) -> VerifyResult<[f32; 2]> {
        let entity = self.entity(name)?;
        let frame = self.app.world.resource::<CanvasRuntime>().frame();
        let rect = frame.node(entity).ok_or("Missing legacy button layout")?.target_rect;
        let viewport = frame.view().ok_or("Missing legacy viewport")?.viewport;
        viewport.target_to_window([rect.x + rect.width * 0.5, rect.y + rect.height * 0.5]).ok_or_else(|| "Invalid legacy button position".into())
    }

    fn legacy_state(&self, counter: me_ecs::Entity, sprite: me_ecs::Entity) -> VerifyResult<(String, i32)> {
        let text = &self.app.world.get::<me_scene::UiText>(counter).ok_or("Missing legacy counter")?.text;
        let order = self.app.world.get::<me_render::SpriteRenderer>(sprite).ok_or("Missing legacy sprite")?.order_in_layer;
        Ok((text.clone(), order))
    }

    pub(crate) fn stop(&mut self, dirty: bool) -> VerifyResult {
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
        require(self.state.game_captured(), "Game capture was not acquired")?;
        let canvas = self.app.world.resource::<CanvasRuntime>();
        require(canvas.focused_input().is_none() && canvas.focused_entity().is_none(), format!("Game capture acquired but Canvas retained focus after Escape: {}", crate::game_nav_bridge::game_focus_label(&self.app)))
    }

    pub(crate) fn click(&mut self, position: [f32; 2]) {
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
            KeyCode::Digit8 => NativeKey::Digit8, KeyCode::ArrowDown => NativeKey::ArrowDown,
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

    pub(crate) fn event(&mut self, event: CanvasEvent) -> VerifyResult {
        match event {
            CanvasEvent::Pointer(action, Some(position)) => {
                if !self.focused { self.focus(true); }
                match action {
                    PointerAction::Press(me_platform::MouseButton::Left) => self.pointer(MouseButton::Left, true, position),
                    PointerAction::Release(me_platform::MouseButton::Left) => self.pointer(MouseButton::Left, false, position),
                    PointerAction::Move => { self.state.game_pointer(&self.tree, position, action); }
                    _ => return Err("Unsupported fixture pointer event".into()),
                }
            }
            CanvasEvent::Wheel { position, delta: me_ui_bridge::CanvasWheelDelta::Lines([x, y]), shift } => {
                if !self.state.game_wheel(&self.tree, position, winit::event::MouseScrollDelta::LineDelta(x, y), shift, &mut self.app) {
                    return Err(format!("Game wheel outside replay slot at {position:?}").into());
                }
            }
            CanvasEvent::StepMs(_) => {}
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

    pub(crate) fn tick(&mut self) -> VerifyResult {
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
