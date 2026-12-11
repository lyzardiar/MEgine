//! EventTrigger verification through the Editor Game input and Play lifecycle.

use super::{Verification, VerifyResult, author_label, author_node, author_reveal, content_fit::set_inspector_width};
use crate::{controls::EditorInputController, keyboard::EditorKeyInput, state::{EditorLayout, EditorState, GameAspect}};
use me_app::App;
use me_platform::KeyCode;
use me_scene::{SceneAsset, TransactionLog, capture_scene_document, scene_record_id};
use me_ui::UiRect;
use me_ui_bridge::canvas_event_trigger_replay::{Replay, SIZE, Step, Trace, attach_replacement_slot, edit_layout, entity};
use serde_json::json;
use std::{fs, path::Path};
use winit::keyboard::KeyCode as NativeKey;

const GAME: &str = "--verify-canvas-event-trigger";
const AUTHOR: &str = "--verify-canvas-event-trigger-authoring";

pub(super) fn dispatch(args: &[String]) -> bool {
    let Some(flag) = args.iter().find(|arg| matches!(arg.as_str(), GAME | AUTHOR)) else { return false };
    if let Err(error) = run(args, flag) {
        eprintln!("Canvas EventTrigger: {error}");
        std::process::exit(1);
    }
    true
}

fn run(args: &[String], flag: &str) -> VerifyResult {
    if !args.iter().any(|arg| arg == "--nographics") { return Err(format!("{flag} requires --nographics").into()); }
    let value = |name: &str| args.iter().position(|arg| arg == name).and_then(|index| args.get(index + 1))
        .filter(|arg| !arg.starts_with("--")).map(String::as_str).ok_or_else(|| format!("{flag} requires {name} with a value"));
    if flag == AUTHOR && !args.iter().any(|arg| matches!(arg.as_str(), "--valid-entity" | "--missing-entity")) {
        let fixture = if args.iter().any(|arg| matches!(arg.as_str(), "--project" | "--scene")) {
            let project = me_project::Project::open(Path::new(value("--project")?))?;
            let scene = if args.iter().any(|arg| arg == "--scene") {
                let path = Path::new(value("--scene")?);
                if path.is_absolute() { path.to_owned() } else { project.scene(Some(path), me_project::Role::Editor, true)?.absolute }
            } else {
                project.scene(Some(Path::new("assets/scenes/ET-06-authoring.mscene.ron")), me_project::Role::Editor, true)?.absolute
            };
            Some((project, scene))
        } else { None };
        return crate::headless_canvas_event_trigger_authoring::verify(Path::new(value(AUTHOR)?), fixture.as_ref().map(|(project, scene)| (project, scene.as_path()))).map_err(Into::into);
    }
    let project = me_project::Project::open(Path::new(value("--project")?))?;
    let scene = project.scene(Some(Path::new(value("--scene")?)), me_project::Role::Editor, true)?.absolute;
    if flag == AUTHOR {
        return capture_author(&project.root, &scene, value("--valid-entity")?, value("--missing-entity")?, Path::new(value(AUTHOR)?));
    }
    let input = Path::new(value("--canvas-event-script")?);
    let report = Path::new(value("--canvas-event-trigger-report")?);
    if Trace::paths(report)?.iter().any(|path| me_project::same_absolute_path(path, input) || me_project::same_absolute_path(path, &scene)) {
        return Err("EventTrigger report paths must be distinct from inputs".into());
    }
    let replay = Replay::load(input)?;
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::for_project(project.root, project.assets);
    state.apply_layout(EditorLayout::Default);
    state.open_scene_document(&scene, &mut app)?;
    state.game_aspect = GameAspect::Free;
    app.world.resource_mut::<me_render::RenderPipelineAsset>().render_scale = 1.0;
    app.world.insert_resource(crate::game_input::GameViewportMetrics { texture_limit: 4096, dpi_scale: 1.0 });
    let mut host = Game { app, state, controls: EditorInputController::default(), snapshot: None };
    Trace::install(&mut host.app.world, replay.case);
    for (index, step) in replay.steps.iter().enumerate() {
        Trace::begin(&mut host.app.world, index);
        if index == 0 && replay.start_in_play { host.step(&Step::Play)?; }
        let restored = host.step(step).map_err(|error| format!("step {index}: {error}"))?;
        Trace::finish_step(&mut host.app.world, json!({"playing": host.state.is_playing, "paused": host.state.is_paused,
            "frozen": host.state.tools.frame_dbg.frozen(2), "captured": host.state.game_capture_owned(), "snapshotRestored": restored}));
    }
    host.app.world.resource::<Trace>().write(report)?;
    println!("Canvas EventTrigger Editor replay: {} steps", replay.steps.len());
    Ok(())
}

struct Game {
    app: App,
    state: EditorState,
    controls: EditorInputController,
    snapshot: Option<EditState>,
}

#[derive(PartialEq)]
struct EditState {
    scene: SceneAsset,
    selection: Option<u64>,
    dirty: bool,
    history: [Vec<(u64, String)>; 2],
}

impl Game {
    fn edit_state(&mut self) -> EditState {
        let world = &mut self.app.world;
        let selection = self.state.selected.and_then(|selected| scene_record_id(world, selected));
        let history = world.resource::<TransactionLog>();
        let history = [history.undo_labels(), history.redo_labels()];
        EditState { scene: capture_scene_document(world, "EventTrigger replay"), selection, dirty: self.state.scene_dirty, history }
    }

    fn sync(&mut self, slot: UiRect) {
        self.app.tick_edit_only();
        self.state.sync_game_slot(&mut self.app, slot);
    }

    fn step(&mut self, step: &Step) -> Result<Option<bool>, String> {
        use crate::tool_state::frame_debugger_actions::Status;
        let slot = UiRect { width: SIZE[0] as f32, height: SIZE[1] as f32, ..Default::default() };
        if let Some((action, position)) = step.pointer() {
            self.state.queue_game_pointer(Some(slot), me_ui::rect_layout::contains_pixel(slot, position), position, action);
        } else if let Some((key, pressed, modifiers)) = step.key() {
            let code = match key {
                KeyCode::Enter => NativeKey::Enter, KeyCode::NumpadEnter => NativeKey::NumpadEnter, KeyCode::Space => NativeKey::Space,
                KeyCode::Escape => NativeKey::Escape, KeyCode::Tab => NativeKey::Tab,
                KeyCode::ArrowUp => NativeKey::ArrowUp, KeyCode::ArrowDown => NativeKey::ArrowDown,
                KeyCode::ArrowLeft => NativeKey::ArrowLeft, KeyCode::ArrowRight => NativeKey::ArrowRight,
                _ => return Err(format!("unsupported EventTrigger replay navigation key {key:?}")),
            };
            self.controls.route_captured_game_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None },
                modifiers, &mut self.state, &mut self.app);
        } else {
            match step {
                Step::Play => {
                    if self.state.is_playing { return Err("Play requires Edit mode".into()); }
                    self.snapshot = Some(self.edit_state());
                    self.state.enter_play_mode(&mut self.app);
                    if !self.state.game_live() { return Err("failed to start Editor Play".into()); }
                    if let Some(error) = self.app.world.get_non_send::<me_script::ScriptHost>().and_then(|host| host.initialization_fault()) {
                        return Err(format!("script initialization failed: {error:?}"));
                    }
                    self.sync(slot);
                }
                Step::Stop => {
                    let snapshot = self.snapshot.take().ok_or("Stop requires Play mode")?;
                    self.state.exit_play_mode(&mut self.app);
                    if self.edit_state() != snapshot { return Err("Stop did not restore the edit scene, selection, dirty flag and history".into()); }
                    return Ok(Some(true));
                }
                Step::Sync => self.sync(slot),
                Step::Layout { edits } => { edit_layout(&mut self.app.world, edits)?; self.sync(slot); }
                Step::AttachReplacementSlot { target_id, missing_slot_id, same_asset_as_slot_id } => {
                    if !self.state.is_playing { return Err("AttachReplacementSlot requires Play mode".into()); }
                    attach_replacement_slot(&mut self.app.world, *target_id, *missing_slot_id, *same_asset_as_slot_id)?;
                    self.sync(slot);
                }
                Step::Focused { focused } => self.state.game_window_focus(&mut self.app, *focused),
                Step::ReleaseCapture => self.state.release_game_input(),
                Step::Select { entity: name } => {
                    if self.state.is_playing { return Err("Select requires Edit mode".into()); }
                    let target = entity(&mut self.app.world, name)?;
                    self.state.select_entity(Some(target), &self.app);
                }
                Step::Pause => { if !self.state.is_paused { self.state.toggle_pause(); } }
                Step::Freeze => self.state.tools.frame_dbg.status = Status::Frozen,
                Step::Resume => {
                    self.state.tools.frame_dbg.status = Status::Disabled;
                    if self.state.is_paused { self.state.toggle_pause(); }
                }
                Step::Step => { self.state.step_play_frame(&mut self.app); self.sync(slot); }
                _ => unreachable!("pointer and key steps handled above"),
            }
        }
        self.state.flush_game_input(&mut self.app);
        Ok(None)
    }
}

fn capture_author(root: &Path, scene: &Path, valid: &str, missing: &str, out: &Path) -> VerifyResult {
    fs::create_dir_all(out)?;
    for (label, width, size) in [("wide", 540.0, [1680, 1050]), ("200px", 200.0, [960, 1050])] {
        let mut editor = Verification::with_dimensions(root, size)?;
        editor.state.open_scene_document(scene, &mut editor.app)?;
        set_inspector_width(&mut editor, width);
        for (state, target, expected) in [("available", valid, "Available"), ("missing", missing, "Missing")] {
            entity(&mut editor.app.world, target)?;
            super::author_select(&mut editor, target);
            let tree = author_reveal(&mut editor, "EventTriggerRow_2_0_Status");
            let status = author_label(&tree, "EventTriggerRow_2_0_Status");
            if !status.starts_with(expected) { return Err(format!("{target:?} Pointer Click row 0 status is {status:?}, expected {expected}").into()); }
            let pane = author_node(&tree, "InspectorBody").computed_rect;
            for id in ["EventTriggerRow_2_0_Target", "EventTriggerRow_2_0_Slot", "EventTriggerRow_2_0_Method", "EventTriggerRow_2_0_Delete"] {
                let control = author_node(&tree, id).computed_rect;
                if control.width <= 0.0 || control.x < pane.x || control.x + control.width > pane.x + pane.width + 0.5 {
                    return Err(format!("{label} Inspector clips {id}").into());
                }
            }
            editor.capture_tree(&tree, None, &out.join(format!("{label}-{state}.png")))?;
        }
    }
    Ok(())
}
