//! Native narrow Inspector numeric editing replay.

use crate::{controls_ctx::find_named_rect, headless_lighting_2d::Editor, keyboard::EditorKeyInput, state::FocusedInput};
use me_ecs::{Entity, LocalTransform};
use me_gpu::{GpuDevice, GpuDeviceConfig};
use me_project::{PROJECT_FILE, ProjectManifest, StagingDir};
use me_scene::SceneName;
use me_ui::{UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{ffi::OsString, fs, path::{Path, PathBuf}, thread};
use winit::{event::Ime, keyboard::{KeyCode, ModifiersState}};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const FLAG: &str = "--verify-inspector-number";
const SIZE: [u32; 2] = [880, 1000];
const ENTITY: &str = "Numeric Sample";
const SCENE: &str = "assets/Numbers.mscene.ron";
const FIELD: &str = "Scrub_Pos_X";
const WELL: &str = "Scrub_Pos_X::well";
const VIEW: &str = "Scrub_Pos_X::inp";
const INPUT: &str = "Scrub_Pos_X::input";
const SELECTION: &str = "Scrub_Pos_X::selection";
const CARET: &str = "Scrub_Pos_X::caret";
const PREEDIT: &str = "Scrub_Pos_X::preedit";
const LONG: &str = "1234567890.123456789012345";
const ORIGINAL: f32 = 12.5;
const COMMITTED: f32 = 23.75;

pub(super) fn run_if_requested(args: &[OsString]) -> Option<Result> {
    if !args.iter().any(|arg| arg == FLAG) { return None; }
    Some((|| {
        let [flag, output] = args else { return Err("Expected --verify-inspector-number <new output directory>".into()); };
        require(flag == FLAG && !output.is_empty() && !output.as_encoded_bytes().starts_with(b"--"), "Expected --verify-inspector-number <new output directory>")?;
        let output = PathBuf::from(output);
        thread::Builder::new().name("inspector-number-replay".into()).stack_size(8 * 1024 * 1024)
            .spawn(move || verify(&output).map_err(|error| error.to_string()))?
            .join().map_err(|_| "Inspector number replay thread panicked")??;
        Ok(())
    })())
}

fn verify(output: &Path) -> Result {
    let requested = std::path::absolute(output)?;
    let parent = requested.parent().ok_or("Expected a new replay directory")?.canonicalize()?;
    let output = parent.join(requested.file_name().ok_or("Expected a new replay directory")?);
    let _parent = me_project::pin_plain_directory(&parent)?;
    fs::create_dir(&output)?;
    let _output = me_project::pin_plain_directory(&output)?;
    let mut report = json!({"test": FLAG, "size": SIZE, "inspector_width": 200, "frames": []});
    let result = replay(&output, &mut report);
    report["passed"] = json!(result.is_ok());
    if let Err(error) = &result { report["error"] = json!(error.to_string()); }
    fs::write(output.join("summary.json"), serde_json::to_vec_pretty(&report)?)?;
    result?;
    println!("Inspector number replay passed ({})", output.display());
    Ok(())
}

fn replay(output: &Path, report: &mut Value) -> Result {
    let project = StagingDir::new(output)?;
    let root = project.path();
    fs::create_dir(root.join("assets"))?;
    me_project::atomic_ron(&root.join(PROJECT_FILE), &ProjectManifest {
        schema_version: 1, name: "Inspector Number Replay".into(), engine_version: env!("CARGO_PKG_VERSION").into(),
        engine_build: None, template: None, startup_scene: SCENE.into(), script_entry: String::new(), scenes: None,
    }, false)?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig { enable_validation: true, ..Default::default() })?;
    report["adapter"] = json!(crate::gpu_label(&gpu));
    let mut editor = Editor::new_isolated(root, gpu);
    editor.app.world.spawn((SceneName(ENTITY.into()), LocalTransform { translation: [ORIGINAL, 2.0, 3.0], ..LocalTransform::IDENTITY }));
    let scene = root.join(SCENE);
    me_scene::save_scene_ron(&scene, &editor.snapshot())?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    editor.state.game_window_focus(&mut editor.app, true);
    editor.layout(SIZE, 200.0);
    let entity = editor.entity(ENTITY)?;
    editor.click(&format!("EntityRow_{}", entity.to_bits()))?;
    require(editor.state.selected == Some(entity), "The Inspector fixture is not selected")?;
    let initial_history = editor.history();
    require(initial_history.1 == 0, "The replay project starts with an empty redo history")?;
    let no_mods = ModifiersState::empty();
    let ctrl = ModifiersState::CONTROL;
    let shift = ModifiersState::SHIFT;
    model(&editor, entity, ORIGINAL, initial_history)?;
    idle(&mut editor, "12.5")?;
    frame(&mut editor, output, report, "00-narrow-idle", &[FIELD, WELL])?;

    editor.click(FIELD)?;
    replace_draft(&mut editor, LONG);
    require(editor.state.focused_input == FocusedInput::InspectorNumber && editor.state.numeric_field.as_deref() == Some("Pos_X") && editor.state.numeric_draft == LONG, "Pos X did not receive the long number draft")?;
    for _ in 0..3 { editor.key(KeyCode::ArrowLeft, no_mods); }
    editor.key(KeyCode::End, shift);
    let start = LONG.len() - 3;
    let display = crate::name_edit::display(&editor.state);
    require(display.selection == (start..LONG.len()) && display.caret == LONG.len(), "The long draft tail is not selected")?;
    let tree = editor.tree();
    let view = control(&tree, VIEW)?;
    require(view.width < 100.0 && control(&tree, INPUT)?.x < view.x, "The narrow field did not scroll to its long draft tail")?;
    within(control(&tree, SELECTION)?, view, "Long-draft selection")?;
    within(control(&tree, CARET)?, view, "Long-draft caret")?;
    frame(&mut editor, output, report, "01-long-selection", &[FIELD, VIEW, INPUT, SELECTION, CARET])?;

    ime(&mut editor, Ime::Preedit("四五".into(), Some((6, 6))));
    let expected = format!("{}四五", &LONG[..start]);
    let tree = editor.tree();
    let view = control(&tree, VIEW)?;
    let underline = control(&tree, PREEDIT)?;
    let caret = control(&tree, CARET)?;
    require(input_text(&tree, INPUT) == Some(expected.as_str()) && find_named_rect(&tree, SELECTION).is_none(), "The candidate text did not replace the visible selection")?;
    require((caret.x - underline.x - underline.width).abs() <= 2.0, "The IME caret is not at the end of the candidate text")?;
    within(underline, view, "IME underline")?;
    within(caret, view, "IME caret")?;
    frame(&mut editor, output, report, "02-ime-preedit", &[FIELD, VIEW, INPUT, PREEDIT, CARET])?;
    editor.key(KeyCode::Enter, no_mods);
    model(&editor, entity, ORIGINAL, initial_history)?;
    require(editor.state.ime_preedit == "四五" && editor.state.numeric_draft == LONG, "Enter committed an active IME composition")?;
    editor.key(KeyCode::Escape, no_mods);
    require(editor.state.ime_preedit.is_empty() && editor.state.numeric_draft == LONG && editor.state.focused_input == FocusedInput::InspectorNumber, "Escape cancelled more than the IME composition")?;
    require(find_named_rect(&editor.tree(), PREEDIT).is_none(), "The cancelled IME underline is still visible")?;
    frame(&mut editor, output, report, "03-ime-cancelled", &[FIELD, VIEW, SELECTION, CARET])?;

    ime(&mut editor, Ime::Preedit("四五".into(), Some((6, 6))));
    ime(&mut editor, Ime::Commit("45".into()));
    require(editor.state.numeric_draft == format!("{}45", &LONG[..start]), "IME commit did not replace the draft selection")?;
    model(&editor, entity, ORIGINAL, initial_history)?;
    editor.key(KeyCode::KeyZ, ctrl);
    require(editor.state.numeric_draft == LONG && crate::name_edit::display(&editor.state).selection == (start..LONG.len()), "Draft Undo did not restore the long number and selection")?;
    model(&editor, entity, ORIGINAL, initial_history)?;
    frame(&mut editor, output, report, "04-draft-undo", &[FIELD, VIEW, SELECTION, CARET])?;
    editor.key(KeyCode::Escape, no_mods);
    idle(&mut editor, "12.5")?;
    model(&editor, entity, ORIGINAL, initial_history)?;
    frame(&mut editor, output, report, "05-draft-cancelled", &[FIELD, WELL])?;

    editor.click(FIELD)?;
    replace_draft(&mut editor, "23.75");
    model(&editor, entity, ORIGINAL, initial_history)?;
    editor.key(KeyCode::Enter, no_mods);
    idle(&mut editor, "23.75")?;
    model(&editor, entity, COMMITTED, (initial_history.0 + 1, 0))?;
    frame(&mut editor, output, report, "06-committed", &[FIELD, WELL])?;
    editor.key(KeyCode::KeyZ, ctrl);
    model(&editor, entity, ORIGINAL, (initial_history.0, 1))?;
    idle(&mut editor, "12.5")?;
    frame(&mut editor, output, report, "07-scene-undo", &[FIELD, WELL])
}

fn replace_draft(editor: &mut Editor, text: &str) {
    editor.key(KeyCode::KeyA, ModifiersState::CONTROL);
    editor.route_key(EditorKeyInput { code: Some(KeyCode::Digit1), pressed: true, repeat: false, text: Some(text) });
}

fn ime(editor: &mut Editor, event: Ime) {
    editor.state.sync_replay_ime(&mut editor.app);
    editor.state.route_native_ime(&mut editor.app, event);
}

fn idle(editor: &mut Editor, expected: &str) -> Result {
    let tree = editor.tree();
    require(editor.state.focused_input != FocusedInput::InspectorNumber && editor.state.numeric_field.is_none() && find_named_rect(&tree, CARET).is_none(), "Inspector number stays focused after editing")?;
    let actual = tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name == "Scrub_Pos_X::v" => Some(text.as_str()),
        _ => None,
    });
    require(actual == Some(expected), format!("Pos X shows {actual:?}, expected {expected:?}"))
}

fn model(editor: &Editor, entity: Entity, x: f32, history: (usize, usize)) -> Result {
    let translation = editor.app.world.get::<LocalTransform>(entity).map(|transform| transform.translation);
    require(translation == Some([x, 2.0, 3.0]) && editor.history() == history, format!("Expected translation [{x}, 2, 3] and history {history:?}, got {translation:?} and {:?}", editor.history()))
}

fn input_text<'a>(tree: &'a UiTree, id: &str) -> Option<&'a str> {
    tree.iter().find_map(|(_, node)| match &node.kind {
        WidgetKind::TextInput { value, .. } if node.name == id => Some(value.as_str()),
        _ => None,
    })
}

fn frame(editor: &mut Editor, output: &Path, report: &mut Value, phase: &str, ids: &[&str]) -> Result {
    let tree = editor.tree();
    let controls = ids.iter().map(|id| {
        let rect = control(&tree, id)?;
        Ok(json!({"id": id, "rect": [rect.x, rect.y, rect.width, rect.height]}))
    }).collect::<Result<Vec<_>>>()?;
    let image = format!("{phase}.png");
    editor.render(&tree, SIZE)?.save(output.join(&image))?;
    report["frames"].as_array_mut().unwrap().push(json!({"phase": phase, "image": image, "controls": controls, "history": editor.history()}));
    Ok(())
}

fn control(tree: &UiTree, id: &str) -> Result<UiRect> {
    find_named_rect(tree, id).filter(|rect| rect.width > 0.0 && rect.height > 0.0).ok_or_else(|| format!("Missing or empty control {id}").into())
}

fn within(rect: UiRect, view: UiRect, label: &str) -> Result {
    require(rect.x >= view.x - 1.0 && rect.x + rect.width <= view.x + view.width + 1.0, format!("{label} is outside the numeric viewport"))
}

fn require(ok: bool, message: impl Into<String>) -> Result {
    if ok { Ok(()) } else { Err(message.into().into()) }
}
