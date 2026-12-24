//! Replay the authoring and Play sidebar against an isolated copy of the BT1 fixture.

use super::{DIRECTIONAL_SCENES, Replay, SCENES, open, start};
use me_scene::animation_2d::blend_tree_evidence::DirectionalReplay;
use crate::{compositor::EditorCompositor, control_actions::handle_unity_command, controls::EditorInputController, inspector_anim2d as doc, keyboard::EditorKeyInput, state::{EditorState, FocusPanel}, workspace};
use me_app::App;
use me_gpu::{GpuDevice, GpuDeviceConfig, OffscreenCaptureTarget};
use me_ui::{DockNode, DockTab, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, path::{Path, PathBuf}, sync::Arc};
use winit::keyboard::{KeyCode, ModifiersState};

const FIXTURE: &str = "assets/animator-blend-tree-1d";
const CONTROLLER: &str = "assets/animator-blend-tree-1d/Animations/BlendTree.controller.ron";

mod override_layer;
pub(super) use override_layer::run as run_override_layer;

pub(super) fn run(project: &Path, output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|e| e.to_string())?;
    for width in [228, 200] {
        let path = output.join(width.to_string());
        fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        let scratch = me_project::StagingDir::new(output).map_err(|e| e.to_string())?;
        let root = scratch.path().canonicalize().map_err(|e| e.to_string())?;
        copy_fixture(&project.join(FIXTURE), &root.join(FIXTURE)).map_err(|e| e.to_string())?;
        let mut capture = Capture::new(gpu.clone(), path, width);
        let (mut state, mut app) = open_sidebar(&root, SCENES[0])?;
        author(&mut capture, &mut state, &mut app, &root.join(CONTROLLER))?;
        let (mut reopened, mut app) = open_sidebar(&root, SCENES[0])?;
        capture.frame("reopened", &reopened, &mut app)?;
        check_pair(&reopened, &app, 2, 8.0, "/A.anim2d.ron")?;
        long_name(&mut capture, &mut reopened, &mut app)?;
        fs::copy(project.join(CONTROLLER), root.join(CONTROLLER)).map_err(|e| e.to_string())?;
        (reopened, app) = open_sidebar(&root, SCENES[0])?;
        play(&mut capture, &mut reopened, &mut app)?;
    }
    Ok(())
}

pub(super) fn run_directional(project: &Path, output: &Path) -> Result<(), String> {
    const FIXTURE: &str = "assets/animator-blend-tree-2d-directional";
    let graph = Path::new(FIXTURE).join("Animations/BlendTree.controller.ron");
    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|e| e.to_string())?;
    for width in [228, 200] {
        let dir = output.join(width.to_string());
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let scratch = me_project::StagingDir::new(output).map_err(|e| e.to_string())?;
        let root = scratch.path().canonicalize().map_err(|e| e.to_string())?;
        copy_fixture(&project.join(FIXTURE), &root.join(FIXTURE)).map_err(|e| e.to_string())?;
        let (mut state, mut app) = open_sidebar(&root, DIRECTIONAL_SCENES[0])?;
        let mut capture = Capture::new(gpu.clone(), dir, width);
        let mut input = EditorInputController::default();
        capture.frame("author", &state, &mut app)?;
        let original = fs::read(root.join(&graph)).map_err(|e| e.to_string())?;
        let history = doc::controller_history_lengths(&state).ok_or("missing authoring Controller")?;
        for (xy, name) in [(["0", "2"], "duplicate"), (["1", "-0.5"], "sorted")] {
            command("Input_AnimBtDirX_0", &mut state, &mut app)?;
            state.numeric_draft = xy[0].into();
            key(&mut input, KeyCode::Tab, &mut state, &mut app);
            state.numeric_draft = xy[1].into();
            key(&mut input, KeyCode::Enter, &mut state, &mut app);
            let frame = capture.frame(name, &state, &mut app)?;
            if name == "duplicate" {
                check_direction(&state, &app, 0, [2.0, 0.0])?;
                if frame["error"].is_null() || doc::controller_history_lengths(&state) != Some(history)
                    || fs::read(root.join(&graph)).map_err(|e| e.to_string())? != original { return Err("invalid XY changed authoring state".into()); }
                key(&mut input, KeyCode::Escape, &mut state, &mut app);
                capture.frame("duplicate-escape", &state, &mut app)?;
            } else {
                check_direction(&state, &app, 3, [1.0, -0.5])?;
                if frame["focus"] != "Input_AnimBtDirY_3" || doc::controller_history_lengths(&state) != Some((history.0 + 1, 0)) {
                    return Err("XY edit did not preserve row focus or make one checkpoint".into());
                }
                key(&mut input, KeyCode::Tab, &mut state, &mut app);
                if state.animator2d.blend.focus() != Some("AnimBtDirClip_3") { return Err("Tab left the sorted direction".into()); }
                capture.frame("sorted-tab", &state, &mut app)?;
            }
        }
        for (key, name, row, xy) in [(KeyCode::KeyZ, "undo", 0, [2.0, 0.0]), (KeyCode::KeyY, "redo", 3, [1.0, -0.5])] {
            doc::key(key, true, &mut state, &mut app);
            check_direction(&state, &app, row, xy)?;
            capture.frame(name, &state, &mut app)?;
        }
        command("AnimSaveAssetBtn", &mut state, &mut app)?;
        (state, app) = open_sidebar(&root, DIRECTIONAL_SCENES[0])?;
        check_direction(&state, &app, 3, [1.0, -0.5])?;
        capture.frame("reopened", &state, &mut app)?;
        let center = state.asset_index.iter().position(|asset| asset.path.ends_with("C.anim2d.ron")).ok_or("missing center asset")?;
        let x = doc::controller(&state, &app).and_then(|graph| graph.parameters.iter().position(|param| param.name == "MoveX")).ok_or("missing X binding")?;
        let y = doc::controller(&state, &app).and_then(|graph| graph.parameters.iter().position(|param| param.name == "MoveY")).ok_or("missing Y binding")?;
        command("AnimBtDirClear", &mut state, &mut app)?;
        if directional_tree(&state, &app)?.center.is_some() { return Err("Center was not cleared".into()); }
        capture.frame("center-cleared", &state, &mut app)?;
        let stamp = doc::blend::clip_stamp(&state).ok_or("missing directional clip target")?;
        command(&format!("AnimBtDirSetCenter_{center}@{stamp}"), &mut state, &mut app)?;
        if directional_tree(&state, &app)?.center.is_none() { return Err("Center was not restored".into()); }
        command(&format!("AnimBtDirSetAxis_0_{y}"), &mut state, &mut app)?;
        let axes = directional_tree(&state, &app)?;
        if axes.parameter_x != "MoveY" || axes.parameter_y != "MoveX" { return Err("axis swap did not apply atomically".into()); }
        capture.frame("axes-swapped", &state, &mut app)?;
        command(&format!("AnimBtDirSetAxis_0_{x}"), &mut state, &mut app)?;
        let previous = directional_tree(&state, &app)?.clone();
        command("AnimBtEnable", &mut state, &mut app)?;
        command(&format!("AnimBtBind_{x}"), &mut state, &mut app)?;
        for row in 0..2 {
            let stamp = doc::blend::clip_stamp(&state).ok_or("missing linear clip target")?;
            command(&format!("AnimBtSetClip_{row}_{center}@{stamp}"), &mut state, &mut app)?;
        }
        command("AnimBtApply", &mut state, &mut app)?;
        let node = doc::controller(&state, &app).and_then(|graph| graph.states.first()).ok_or("missing Move state")?;
        if node.blend_tree_1d.is_none() || node.blend_tree_2d_directional.is_some() { return Err("mode change did not replace the tree".into()); }
        capture.frame("linear", &state, &mut app)?;
        doc::key(KeyCode::KeyZ, true, &mut state, &mut app);
        if directional_tree(&state, &app)? != &previous { return Err("Undo did not restore the complete directional tree".into()); }
        capture.frame("directional-undo", &state, &mut app)?;
        let mut short = Capture::with_height(capture.gpu.clone(), capture.output.clone(), capture.sidebar_width, 300);
        directional_long_names(&mut short, &mut state, &mut app, &mut input).map_err(|error| format!("{width}px: {error}"))?;
        fs::write(root.join(&graph), original).map_err(|e| e.to_string())?;
        (state, app) = open_sidebar(&root, DIRECTIONAL_SCENES[0])?;
        let replay = Replay::Directional(DirectionalReplay::Weights);
        let initial = start(replay, &mut state, &mut app)?;
        command("Win_Animator", &mut state, &mut app)?;
        let output = capture.output.clone();
        let mut step = 0;
        replay.record(&mut app, initial, &output, |app| {
            state.step_play_frame(app);
            step += 1;
            if matches!(step, 1 | 2 | 6) {
                capture.frame(&format!("play-f{step}"), &state, app)?;
                if state.animator2d.blend.has_tab_stops() { return Err("directional Play controls are editable".into()); }
            }
            if step == 6 {
                command("PauseButton", &mut state, app)?;
                command("PauseButton", &mut state, app)?;
                let frame = capture.frame("pause-f6", &state, app)?;
                if !state.is_paused || !frame["labels"].as_array().is_some_and(|labels| labels.iter().any(|label| label == "F6  X 1  Y -1")) {
                    return Err("Pause lost directional F6".into());
                }
            }
            Ok(())
        })?;
        command("StopButton", &mut state, &mut app)?;
        command("Win_Animator", &mut state, &mut app)?;
        command("AnimState_0", &mut state, &mut app)?;
        capture.frame("stop", &state, &mut app)?;
        check_direction(&state, &app, 0, [2.0, 0.0])?;
        if state.is_playing || state.is_paused || !state.animator2d.blend.has_tab_stops() { return Err("Stop did not restore directional authoring".into()); }
    }
    Ok(())
}

fn directional_tree<'a>(state: &'a EditorState, app: &'a App) -> Result<&'a me_anim::controller::BlendTree2DDirectional, String> {
    doc::controller(state, app).and_then(|controller| controller.states.first()?.blend_tree_2d_directional.as_ref()).ok_or_else(|| "missing directional Move tree".into())
}

fn check_direction(state: &EditorState, app: &App, row: usize, xy: [f32; 2]) -> Result<(), String> {
    let direction = doc::controller(state, app).and_then(|controller| controller.states.first()?.blend_tree_2d_directional.as_ref()?.directions.get(row));
    direction.is_some_and(|child| [child.x, child.y] == xy && child.clip.path.ends_with("/E.anim2d.ron"))
        .then_some(()).ok_or_else(|| format!("expected direction E {xy:?} in row {row}"))
}

fn directional_long_names(capture: &mut Capture, state: &mut EditorState, app: &mut App, input: &mut EditorInputController) -> Result<(), String> {
    const X: &str = "MoveX-Long-Speed-Parameter-For-Directional-Movement";
    const Y: &str = "MoveY-Long-Speed-Parameter-For-Directional-Movement";
    const CENTER: &str = "Center-Long-Name-For-Checking-Directional-Sidebar-Truncation-And-Full-Name-Wrapping-Across-The-Editor-Viewport";
    const DIRECTION: &str = "E-Long-Name-For-Checking-Directional-Sidebar-Truncation";
    doc::edit_controller(state, app, |_, graph| {
        for name in [X, Y] {
            graph.parameters.push(me_anim::controller::AnimatorParam { name: name.into(), value: me_anim::controller::AnimatorParamValue::Float(0.0) });
        }
        let tree = graph.states[0].blend_tree_2d_directional.as_mut().unwrap();
        tree.parameter_x = X.into();
        tree.parameter_y = Y.into();
        let clip = tree.center.as_mut().unwrap();
        clip.path = clip.path.replace("/C.anim2d.ron", &format!("/{CENTER}.anim2d.ron"));
        let clip = &mut tree.directions[3].clip;
        clip.path = clip.path.replace("/E.anim2d.ron", &format!("/{DIRECTION}.anim2d.ron"));
    }).ok_or("missing directional Controller for long-label replay")?;
    doc::blend::reset(state);
    capture.layout(state, app);
    tab_to_motion(capture, input, state, app)?;
    let mut order = vec!["AnimBtDirAxis_0".into(), "AnimBtDirAxis_1".into(), "AnimBtDirCenter".into(), "AnimBtDirClear".into()];
    for row in 0..4 {
        for field in ["Input_AnimBtDirX", "Input_AnimBtDirY", "AnimBtDirClip", "AnimBtDirRemove"] { order.push(format!("{field}_{row}")); }
    }
    order.push("AnimBtDirAdd".into());
    for id in order {
        key(input, KeyCode::Tab, state, app);
        if state.animator2d.blend.focus() != Some(id.as_str()) { return Err(format!("Tab expected {id}, got {:?}", state.animator2d.blend.focus())); }
        if id == "AnimBtMotion" {
            input.modifiers = ModifiersState::SHIFT;
            key(input, KeyCode::Tab, state, app);
            input.modifiers = ModifiersState::empty();
            if state.animator2d.blend.focus() != Some("Input_AnimBtDefault_3") { return Err("Shift+Tab did not reach the last parameter".into()); }
            key(input, KeyCode::Tab, state, app);
            if state.animator2d.blend.focus() != Some("AnimBtMotion") { return Err("Tab did not return to Motion".into()); }
        }
        let (name, expected) = match id.as_str() {
            "AnimBtDirAxis_0" => ("long-x", X),
            "AnimBtDirAxis_1" => ("long-y", Y),
            "AnimBtDirCenter" => ("long-center", CENTER),
            "AnimBtDirClip_3" => ("short-long-name", DIRECTION),
            _ => continue,
        };
        let scroll_before = state.animator2d.blend.scroll.get();
        let frame = capture.frame(name, state, app)?;
        check_tooltip(&frame, name, expected)?;
        if id == "AnimBtDirCenter" && frame["tooltip"]["rect"][3].as_f64().unwrap_or_default() <= 22.0 { return Err("Center tooltip did not wrap to fit the viewport".into()); }
        if id == "AnimBtDirClip_3" && state.animator2d.blend.scroll.get() <= scroll_before { return Err("long direction Clip did not scroll into view".into()); }
        state.focus_panel = FocusPanel::Scene;
        let tree = capture.layout(state, app);
        if tree.iter().any(|(_, node)| node.name == "AnimBt::tooltip") { return Err("hover probe started with a tooltip already visible".into()); }
        let rect = workspace::find_rect(&tree, &id).ok_or_else(|| format!("missing hover target {id}"))?;
        let [x, y] = [rect.x + rect.width * 0.5, rect.y + rect.height * 0.5];
        input.handle_cursor_moved(x, y, Some(&tree), state, app);
        state.flush_game_pointer(app);
        state.hovered = crate::controls::hover_name(&tree, x, y);
        if state.hovered != id { return Err(format!("hover expected {id}, got {}", state.hovered)); }
        let frame = capture.frame(&format!("{name}-hover"), state, app)?;
        check_tooltip(&frame, &format!("{id} hover"), expected)?;
        state.hovered.clear();
        state.focus_panel = FocusPanel::Animator;
    }
    input.modifiers = ModifiersState::SHIFT;
    key(input, KeyCode::Tab, state, app);
    if state.animator2d.blend.focus() != Some("AnimBtDirRemove_3") { return Err("Shift+Tab did not return from Add Direction to Delete".into()); }
    key(input, KeyCode::Tab, state, app);
    input.modifiers = ModifiersState::empty();
    if state.animator2d.blend.focus() != Some("AnimBtDirClip_3") { return Err("Shift+Tab did not return from Delete to Clip".into()); }
    key(input, KeyCode::Tab, state, app);
    let history = doc::controller_history_lengths(state).ok_or("missing Controller before Delete")?;
    let previous = directional_tree(state, app)?.clone();
    key(input, KeyCode::Enter, state, app);
    let frame = capture.frame("long-name-deleted", state, app)?;
    if frame["focus"] != "Input_AnimBtDirX_2" || directional_tree(state, app)?.directions != previous.directions[..3]
        || doc::controller_history_lengths(state) != Some((history.0 + 1, 0)) { return Err("Delete did not remove the focused row in one checkpoint and focus its neighbor".into()); }
    doc::key(KeyCode::KeyZ, true, state, app);
    if directional_tree(state, app)? != &previous { return Err("Undo did not restore the deleted direction".into()); }
    Ok(())
}

fn check_tooltip(frame: &Value, trigger: &str, expected: &str) -> Result<(), String> {
    let tip = &frame["tooltip"];
    if tip["node"] != "AnimBt::tooltip" || tip["text"] != expected || tip["ellipsis"] != false || tip["visible"] != true || tip["hit_test_transparent"] != true {
        return Err(format!("{trigger}: expected a visible full-name tooltip {expected:?}, got {tip}"));
    }
    Ok(())
}

fn copy_fixture(source: &Path, target: &Path) -> std::io::Result<()> {
    fs::create_dir_all(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let dst = target.join(entry.file_name());
        if entry.file_type()?.is_dir() { copy_fixture(&entry.path(), &dst)?; }
        else { fs::copy(entry.path(), dst)?; }
    }
    Ok(())
}

fn open_sidebar(root: &Path, scene: &str) -> Result<(EditorState, App), String> {
    let (mut state, mut app) = open(root, &root.join(scene))?;
    state.show_activity_bar = false;
    state.dock.main = DockNode::Tabs { tabs: vec![DockTab::new("animator", "Animator", true)], active: 0 };
    state.dock.floating.clear();
    state.dock.maximized = None;
    state.select_by_name(&mut app, "PlayerHost");
    doc::sync_controller(&mut state, &app);
    command("AnimState_0", &mut state, &mut app)?;
    Ok((state, app))
}

fn command(id: &str, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    handle_unity_command(id, state, app, None).then_some(()).ok_or_else(|| format!("unhandled command {id}"))
}

fn check_pair(state: &EditorState, app: &App, row: usize, threshold: f32, suffix: &str) -> Result<(), String> {
    let tree = doc::controller(state, app).and_then(|ctrl| ctrl.states.first()).and_then(|node| node.blend_tree_1d.as_ref()).ok_or("missing Move blend tree")?;
    tree.children.get(row).is_some_and(|child| child.threshold == threshold && child.clip.path.ends_with(suffix))
        .then_some(()).ok_or_else(|| format!("expected {threshold} / {suffix} in child {row}"))
}

fn key(input: &mut EditorInputController, code: KeyCode, state: &mut EditorState, app: &mut App) {
    for pressed in [true, false] {
        input.route_key(EditorKeyInput { code: Some(code), pressed, repeat: false, text: None }, state, app, None);
    }
}

// The Parameters section precedes the selected state's Motion field. Traverse it
// with routed keys and stop if the actual tab order cycles without reaching Motion.
fn tab_to_motion(capture: &Capture, input: &mut EditorInputController, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    loop {
        key(input, KeyCode::Tab, state, app);
        let tree = capture.layout(state, app);
        let id = state.animator2d.blend.focus().ok_or("Tab did not focus an Animator control")?;
        if !seen.insert(id.to_owned()) { return Err(format!("Tab cycled at {id} before reaching Motion")); }
        if id == "AnimBtMotion" {
            let sidebar = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("missing Animator sidebar")?;
            let (_, motion) = tree.iter().find(|(_, node)| node.name == id).ok_or("missing Motion control")?;
            let r = motion.computed_rect;
            if motion.style.border_color != doc::CYAN || r.width <= 0.0 || r.height <= 0.0
                || !sidebar.contains(r.x + 0.1, r.y + 0.1) || !sidebar.contains(r.x + r.width - 0.1, r.y + r.height - 0.1) {
                return Err("Tab focused Motion without revealing its focus ring inside the sidebar".into());
            }
            return Ok(());
        }
    }
}

fn author(capture: &mut Capture, state: &mut EditorState, app: &mut App, graph: &Path) -> Result<(), String> {
    let original = fs::read(graph).map_err(|e| e.to_string())?;
    let mut input = EditorInputController::default();
    capture.frame("author", state, app)?;
    tab_to_motion(capture, &mut input, state, app)?;
    for (name, anchor) in [("float-picker", "AnimBtParam"), ("clip-picker", "AnimBtClip_0")] {
        if anchor == "AnimBtClip_0" {
            key(&mut input, KeyCode::Tab, state, app);
            if state.animator2d.blend.focus() != Some("Input_AnimBtThreshold_0") {
                return Err(format!("Tab from Float expected the first threshold, got {:?}", state.animator2d.blend.focus()));
            }
        }
        key(&mut input, KeyCode::Tab, state, app);
        if state.animator2d.blend.focus() != Some(anchor) {
            return Err(format!("Tab expected {anchor}, got {:?}", state.animator2d.blend.focus()));
        }
        capture.layout(state, app);
        key(&mut input, KeyCode::Enter, state, app);
        if state.canvas_picker.as_deref() != Some(anchor) { return Err(format!("Tab did not open {anchor}")); }
        capture.frame(name, state, app)?;
        key(&mut input, KeyCode::Escape, state, app);
    }
    let history = doc::controller_history_lengths(state).ok_or("missing authoring Controller")?;
    for (value, name) in [("0", "duplicate-zero"), ("-0", "duplicate-negative-zero"), ("8", "sorted")] {
        command("Input_AnimBtThreshold_0", state, app)?;
        state.numeric_draft = value.into();
        key(&mut input, KeyCode::Enter, state, app);
        let report = capture.frame(name, state, app)?;
        if value == "8" {
            check_pair(state, app, 2, 8.0, "/A.anim2d.ron")?;
            if report["focus"] != "Input_AnimBtThreshold_2" { return Err("sort lost the threshold focus".into()); }
            key(&mut input, KeyCode::Tab, state, app);
            if state.animator2d.blend.focus() != Some("AnimBtClip_2") { return Err("Tab did not follow the sorted child".into()); }
            capture.frame("sorted-tab", state, app)?;
        } else {
            check_pair(state, app, 0, -2.0, "/A.anim2d.ron")?;
            check_pair(state, app, 1, 0.0, "/B.anim2d.ron")?;
            if report["focus"] != "Input_AnimBtThreshold_0" || report["error"].is_null()
                || doc::controller_history_lengths(state) != Some(history) || fs::read(graph).map_err(|e| e.to_string())? != original {
                return Err(format!("{name} changed authoring state or lacked inline feedback"));
            }
            key(&mut input, KeyCode::Escape, state, app);
            capture.frame(&format!("{name}-escape"), state, app)?;
        }
    }
    for (code, name, row, threshold) in [(KeyCode::KeyZ, "undo", 0, -2.0), (KeyCode::KeyY, "redo", 2, 8.0)] {
        doc::key(code, true, state, app);
        check_pair(state, app, row, threshold, "/A.anim2d.ron")?;
        capture.frame(name, state, app)?;
    }
    command("AnimSaveAssetBtn", state, app)?;
    Ok(())
}

fn play(capture: &mut Capture, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    let replay = Replay::Weights;
    let initial = start(replay, state, app)?;
    command("Win_Animator", state, app)?;
    let output = capture.output.clone();
    let mut step = 0;
    replay.record(app, initial, &output, |app| {
        state.step_play_frame(app);
        step += 1;
        if matches!(step, 2 | 4) {
            capture.frame(&format!("play-f{step}"), state, app)?;
            if state.animator2d.blend.has_tab_stops() { return Err("Play sidebar still has editable tab stops".into()); }
        }
        if step == 4 {
            // Step pauses the simulation. Resume and pause through the toolbar without advancing it.
            command("PauseButton", state, app)?;
            if state.is_paused { return Err("Pause button did not resume Play".into()); }
            command("PauseButton", state, app)?;
            let mut input = EditorInputController::default();
            key(&mut input, KeyCode::Tab, state, app);
            let paused = capture.frame("pause-f4", state, app)?;
            if !state.is_paused || !paused["labels"].as_array().is_some_and(|labels| labels.iter().any(|label| label == "F4 · MoveX = 3")) {
                return Err("Pause did not retain the F4 publication".into());
            }
        }
        Ok(())
    })?;
    command("StopButton", state, app)?;
    command("Win_Animator", state, app)?;
    command("AnimState_0", state, app)?;
    capture.frame("stop", state, app)?;
    if state.is_playing || state.is_paused || !state.animator2d.blend.has_tab_stops() { return Err("Stop did not restore the authoring sidebar".into()); }
    check_pair(state, app, 0, -2.0, "/A.anim2d.ron")?;
    Ok(())
}

fn long_name(capture: &mut Capture, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    doc::edit_controller(state, app, |_, controller| {
        if let Some(tree) = controller.states.first_mut().and_then(|node| node.blend_tree_1d.as_mut()) {
            let clip = &mut tree.children[2].clip;
            clip.path = clip.path.replace("/A.anim2d.ron", "/A-Long-Name-For-Checking-Sidebar-Truncation.anim2d.ron");
        }
    }).ok_or("missing Controller for long-label replay")?;
    let mut short = Capture::with_height(capture.gpu.clone(), capture.output.clone(), capture.sidebar_width, 300);
    command("AnimBtClip_2", state, app)?;
    let mut input = EditorInputController::default();
    key(&mut input, KeyCode::Escape, state, app);
    short.frame("short-long-name", state, app)?;
    Ok(())
}

struct Capture {
    gpu: Arc<GpuDevice>,
    compositor: EditorCompositor,
    target: OffscreenCaptureTarget,
    output: PathBuf,
    sidebar_width: u32,
    size: [u32; 2],
}

impl Capture {
    fn new(gpu: Arc<GpuDevice>, output: PathBuf, sidebar_width: u32) -> Self {
        Self::with_height(gpu, output, sidebar_width, 480)
    }

    fn with_height(gpu: Arc<GpuDevice>, output: PathBuf, sidebar_width: u32, height: u32) -> Self {
        let size = [sidebar_width + 181, height];
        Self::with_size(gpu, output, sidebar_width, size)
    }

    fn with_size(gpu: Arc<GpuDevice>, output: PathBuf, sidebar_width: u32, size: [u32; 2]) -> Self {
        let target = OffscreenCaptureTarget::new(&gpu, size[0], size[1]);
        let compositor = EditorCompositor::new(gpu.clone(), target.format);
        Self { gpu, compositor, target, output, sidebar_width, size }
    }

    fn layout(&self, state: &EditorState, app: &mut App) -> UiTree {
        workspace::layout_published_workspace(app, state, self.size[0] as f32, self.size[1] as f32)
    }

    fn frame(&mut self, name: &str, state: &EditorState, app: &mut App) -> Result<Value, String> {
        let tree = self.layout(state, app);
        let sidebar = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("missing Animator sidebar")?;
        if (sidebar.width - self.sidebar_width as f32).abs() > 0.02 { return Err(format!("unexpected sidebar width {}", sidebar.width)); }
        self.render_tree(name, state, app, &tree)?;
        let tooltip = tree.iter().find_map(|(_, node)| {
            let WidgetKind::Label { text, .. } = &node.kind else { return None };
            if node.name != "AnimBt::tooltip" { return None; }
            let rect = node.computed_rect;
            let visible = rect.x >= 0.0 && rect.y >= 0.0 && rect.width > 0.0 && rect.height > 0.0
                && rect.x + rect.width <= self.size[0] as f32 && rect.y + rect.height <= self.size[1] as f32;
            Some(json!({"node": node.name, "text": text, "visible": visible, "ellipsis": node.style.ellipsis, "hit_test_transparent": node.style.hit_test_transparent,
                "rect": [rect.x, rect.y, rect.width, rect.height]}))
        });
        let ssm_nodes: Vec<_> = tree.iter().filter_map(|(_, node)| {
            let text = match &node.kind {
                WidgetKind::Button { label, .. } if node.name.starts_with("AnimSSMEdge_") => label,
                WidgetKind::Label { text, .. } if node.name.starts_with("AnimSSMPreview_") => text,
                _ => return None,
            };
            let r = node.computed_rect;
            Some(json!({"node": node.name, "text": text, "rect": [r.x, r.y, r.width, r.height], "ellipsis": node.style.ellipsis}))
        }).collect();
        let report = json!({"sidebar_width": sidebar.width, "focus": state.animator2d.blend.focus(), "hovered": state.hovered, "tooltip": tooltip,
            "error": state.animator2d.blend.issue(), "picker": state.canvas_picker,
            "scroll": state.animator2d.blend.scroll.get(), "labels": labels(&tree), "ssm_nodes": ssm_nodes});
        fs::write(self.output.join(format!("{name}.json")), serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        Ok(report)
    }

    fn render_tree(&mut self, name: &str, state: &EditorState, app: &App, tree: &UiTree) -> Result<(), String> {
        let paint = self.compositor.collect_ui_paint(tree);
        self.compositor.render_frame(&[], crate::overlay_cfg(app, state), false, &paint, &self.target.view, self.size);
        let pixels = self.target.readback_rgba8(&self.gpu).map_err(|e| e.to_string())?;
        image::RgbaImage::from_raw(self.size[0], self.size[1], pixels).ok_or("invalid offscreen buffer")?
            .save(self.output.join(format!("{name}.png"))).map_err(|e| e.to_string())
    }
}

fn labels(tree: &UiTree) -> Vec<&str> {
    tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } => Some(text.as_str()),
        _ => None,
    }).collect()
}

fn click_ssm(input: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut App, id: &str) -> Result<(), String> {
    use winit::event::{ElementState, MouseButton};
    let rect = workspace::find_rect(tree, id).ok_or_else(|| format!("missing {id}"))?;
    let (x, y) = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let hit = crate::controls_ctx::hover_name(tree, x, y);
    if hit != id { return Err(format!("{id} center hit {hit:?}")); }
    input.handle_cursor_moved(x, y, Some(tree), state, app);
    for event in [ElementState::Pressed, ElementState::Released] {
        input.handle_mouse_button(MouseButton::Left, event, tree, state, app, None);
    }
    Ok(())
}

fn ssm_tab(input: &mut EditorInputController, cap: &Capture, state: &mut EditorState, app: &mut App, reverse: bool, id: &str) -> Result<(), String> {
    input.modifiers = if reverse { ModifiersState::SHIFT } else { ModifiersState::empty() };
    key(input, KeyCode::Tab, state, app);
    input.modifiers = ModifiersState::empty();
    let tree = cap.layout(state, app);
    let sidebar = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("missing keyboard replay sidebar")?;
    let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing focus stop {id}"))?;
    let r = node.computed_rect;
    if state.animator2d.blend.focus() != Some(id) || node.style.border_color != doc::CYAN || (sidebar.width - 200.0).abs() > 0.02
        || !sidebar.contains(r.x + 0.1, r.y + 0.1) || !sidebar.contains(r.x + r.width - 0.1, r.y + r.height - 0.1) {
        return Err(format!("200 px sidebar did not reveal focus on {id}, focus: {:?}", state.animator2d.blend.focus()));
    }
    Ok(())
}

fn ssm_tab_to_edge_source(input: &mut EditorInputController, cap: &Capture, state: &mut EditorState, app: &mut App) -> Result<(), String> {
    // Each Trigger parameter exposes Name, Type and Delete ahead of the selected edge.
    let count = doc::controller(state, app).ok_or("missing SSM fixture controller")?.parameters.len();
    for index in 0..count {
        for prefix in ["Input_AnimBtName", "AnimBtType", "AnimBtDelete"] {
            ssm_tab(input, cap, state, app, false, &format!("{prefix}_{index}"))?;
        }
    }
    ssm_tab(input, cap, state, app, false, "AnimSSMSource")
}

pub(super) fn run_sub_state_machine(project: &Path, output: &Path) -> Result<(), String> {
    use crate::animator_sub_state_machine::Selection;
    use me_anim::controller::GraphEntry2D;
    use me_scene::animation_2d::{AnimationRuntime2D, blend_tree_evidence::SUB_STATE_MACHINE_SCENES};
    use winit::event::{ElementState, MouseButton};
    const FIXTURE: &str = "assets/animator-sub-state-machine-2d";
    let scene = SUB_STATE_MACHINE_SCENES[0];
    fs::create_dir_all(output).map_err(|error| error.to_string())?;
    let scratch = me_project::StagingDir::new(output).map_err(|error| error.to_string())?;
    let root = scratch.path().canonicalize().map_err(|error| error.to_string())?;
    copy_fixture(&project.join(FIXTURE), &root.join(FIXTURE)).map_err(|error| error.to_string())?;
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).map_err(|error| error.to_string())?;
    let (mut state, mut app) = open_sidebar(&root, scene)?;
    let mut capture = Capture::with_height(gpu, output.to_owned(), 200, 740);
    let mut graph_capture = Capture::with_size(capture.gpu.clone(), output.to_owned(), 228, [1024, 740]);
    let mut input = EditorInputController::default();
    let snapshot = |state: &EditorState, app: &App| doc::controller(state, app).and_then(|ctrl| ctrl.sub_state_machine_2d.clone()).ok_or("Missing fixture graph");
    let original = snapshot(&state, &app)?;
    graph_capture.frame("ssm-08a-root", &state, &mut app)?;
    command("AnimSSMGroup_6", &mut state, &mut app)?;
    key(&mut input, KeyCode::Enter, &mut state, &mut app);
    if state.animator2d.graph.group != Some(6) { return Err("Enter did not open group A".into()); }
    let tree = capture.layout(&state, &mut app);
    if workspace::find_rect(&tree, "AnimSSMRoot").is_none() || workspace::find_rect(&tree, "AnimNode_Exit::box").is_none() {
        return Err("missing subgraph breadcrumb or Exit".into());
    }
    capture.frame("ssm-08a-sidebar-200", &state, &mut app)?;
    graph_capture.frame("ssm-08a-group-a", &state, &mut app)?;
    let tree = graph_capture.layout(&state, &mut app);
    click_ssm(&mut input, &tree, &mut state, &mut app, "AnimSSMRoot")?;
    for _ in 0..2 {
        let tree = graph_capture.layout(&state, &mut app);
        click_ssm(&mut input, &tree, &mut state, &mut app, "AnimSSMGroup_6")?;
    }
    if state.animator2d.graph.group != Some(6) || doc::controller_history_lengths(&state) != Some((0, 0)) {
        return Err("double-click did not open A with zero transactions".into());
    }
    input.modifiers = ModifiersState::ALT;
    key(&mut input, KeyCode::ArrowUp, &mut state, &mut app);
    input.modifiers = ModifiersState::empty();
    if state.animator2d.graph.group.is_some() { return Err("Alt+Up did not return to root".into()); }
    for (id, widget) in [(11, "AnimSSMEdge_11"), (12, "AnimSSMEdge_12")] {
        let tree = graph_capture.layout(&state, &mut app);
        click_ssm(&mut input, &tree, &mut state, &mut app, widget)?;
        if state.animator2d.graph.selection != Some(Selection::Edge(id)) { return Err(format!("click did not select edge #{id}")); }
        graph_capture.frame(&format!("ssm-08a-edit-edge-{id}"), &state, &mut app)?;
    }
    command("AnimSSMOpen_6", &mut state, &mut app)?;
    command("AnimSSMEdge_10", &mut state, &mut app)?;
    capture.layout(&state, &mut app);
    ssm_tab_to_edge_source(&mut input, &capture, &mut state, &mut app)?;
    ssm_tab(&mut input, &capture, &mut state, &mut app, false, "AnimSSMTarget")?;
    ssm_tab(&mut input, &capture, &mut state, &mut app, true, "AnimSSMSource")?;
    capture.frame("ssm-08a-focus-source", &state, &mut app)?;
    key(&mut input, KeyCode::Enter, &mut state, &mut app);
    if state.animator2d.graph.group != Some(6) || state.animator2d.graph.selection != Some(Selection::Node(GraphEntry2D::Leaf(3))) {
        return Err("keyboard source did not focus A2".into());
    }
    command("AnimSSMEdge_10", &mut state, &mut app)?;
    capture.layout(&state, &mut app);
    ssm_tab_to_edge_source(&mut input, &capture, &mut state, &mut app)?;
    ssm_tab(&mut input, &capture, &mut state, &mut app, false, "AnimSSMTarget")?;
    capture.frame("ssm-08a-focus-target", &state, &mut app)?;
    key(&mut input, KeyCode::Enter, &mut state, &mut app);
    if state.animator2d.graph.group != Some(7) || state.animator2d.graph.selection != Some(Selection::Node(GraphEntry2D::Leaf(4))) {
        return Err("cross-graph target did not focus B Entry's default leaf".into());
    }
    command("AnimSSMRoot", &mut state, &mut app)?;
    command("AnimSSMGroup_7", &mut state, &mut app)?;
    command("AnimDelStateBtn", &mut state, &mut app)?;
    let preview = capture.frame("ssm-08b-delete-preview", &state, &mut app)?;
    let tree = capture.layout(&state, &mut app);
    let sidebar = workspace::find_rect(&tree, "AnimatorSidebar").ok_or("missing delete preview viewport")?;
    for (index, expected) in ["移除 1 个叶", "根入口 Idle", "清除 4 条边", "#10  A2 → B", "#11  B1 → Done", "#12  Done → B", "#13  B1 → Idle"].into_iter().enumerate() {
        let id = format!("AnimSSMPreview_{index}");
        let (_, node) = tree.iter().find(|(_, node)| node.name == id).ok_or_else(|| format!("missing preview row {id}"))?;
        let r = node.computed_rect;
        if node.style.ellipsis || !matches!(&node.kind, WidgetKind::Label { text, .. } if text == expected)
            || !sidebar.contains(r.x + 0.1, r.y + 0.1) || !sidebar.contains(r.x + r.width - 0.1, r.y + r.height - 0.1) {
            return Err(format!("delete preview hid {expected}: {}", preview["ssm_nodes"]));
        }
    }
    ssm_tab(&mut input, &capture, &mut state, &mut app, false, "AnimSSMConfirm")?;
    ssm_tab(&mut input, &capture, &mut state, &mut app, true, "AnimSSMCancel")?;
    capture.frame("ssm-08b-focus-cancel", &state, &mut app)?;
    key(&mut input, KeyCode::Enter, &mut state, &mut app);
    if state.animator2d.graph.has_preview() || doc::controller_history_lengths(&state) != Some((0, 0)) || snapshot(&state, &app)? != original {
        return Err("keyboard cancel changed the graph or left the preview open".into());
    }
    command("AnimDelStateBtn", &mut state, &mut app)?;
    key(&mut input, KeyCode::Escape, &mut state, &mut app);
    if state.animator2d.graph.has_preview() || doc::controller_history_lengths(&state) != Some((0, 0)) { return Err("Escape did not cancel with zero transactions".into()); }
    command("AnimDelStateBtn", &mut state, &mut app)?;
    capture.layout(&state, &mut app);
    ssm_tab(&mut input, &capture, &mut state, &mut app, false, "AnimSSMConfirm")?;
    capture.frame("ssm-08b-focus-confirm", &state, &mut app)?;
    key(&mut input, KeyCode::Enter, &mut state, &mut app);
    if doc::controller_history_lengths(&state) != Some((1, 0)) || snapshot(&state, &app)?.groups.iter().any(|group| group.id == 7) {
        return Err("delete did not commit exactly once".into());
    }
    if !doc::key(KeyCode::KeyZ, true, &mut state, &mut app) || snapshot(&state, &app)? != original {
        return Err("Undo did not restore graph IDs, routes and layout".into());
    }
    capture.frame("ssm-08b-undo", &state, &mut app)?;
    if !doc::key(KeyCode::KeyY, true, &mut state, &mut app) || snapshot(&state, &app)?.groups.iter().any(|group| group.id == 7) {
        return Err("Redo did not remove group B".into());
    }
    doc::key(KeyCode::KeyZ, true, &mut state, &mut app);
    doc::save_controller(&mut state);
    (state, app) = open_sidebar(&root, scene)?;
    if snapshot(&state, &app)? != original { return Err("reopened graph differs from restored fixture".into()); }
    command("AnimSSMOpen_6", &mut state, &mut app)?;
    command("AnimSSMEdge_10", &mut state, &mut app)?;
    command("AnimSSMTarget", &mut state, &mut app)?;
    if state.animator2d.graph.group != Some(7) || state.animator2d.graph.selection != Some(Selection::Node(GraphEntry2D::Leaf(4))) {
        return Err("reopened edge did not locate B Entry's default leaf".into());
    }
    command("AnimSSMOpen_6", &mut state, &mut app)?;
    command("AnimState_1", &mut state, &mut app)?;
    command("AnimBeginTransBtn", &mut state, &mut app)?;
    command("AnimState_3", &mut state, &mut app)?;
    if doc::controller_history_lengths(&state) != Some((0, 0)) || snapshot(&state, &app)? != original {
        return Err("cross-group direct connection changed the graph".into());
    }
    command("AnimSSMCancel", &mut state, &mut app)?;
    let prior_selection = state.animator2d.graph.selection;
    let drag_link = |input: &mut EditorInputController, tree: &UiTree, state: &mut EditorState, app: &mut App, from, to| -> Result<(), String> {
        for (widget, event) in [(from, ElementState::Pressed), (to, ElementState::Released)] {
            let rect = workspace::find_rect(tree, widget).ok_or_else(|| format!("missing {widget}"))?;
            input.handle_cursor_moved(rect.x + rect.width * 0.5, rect.y + rect.height * 0.5, Some(tree), state, app);
            input.handle_mouse_button(MouseButton::Left, event, tree, state, app, None);
        }
        Ok(())
    };
    let tree = capture.layout(&state, &mut app);
    drag_link(&mut input, &tree, &mut state, &mut app, "AnimSSMPort_Any", "AnimNode_Entry::box")?;
    let tree = capture.layout(&state, &mut app);
    if workspace::find_rect(&tree, "AnimSSMError").is_none() || state.animator2d.graph.selection != prior_selection
        || doc::controller_history_lengths(&state) != Some((0, 0)) || snapshot(&state, &app)? != original {
        return Err("invalid pointer connection lacked feedback or changed selection/history".into());
    }
    for id in ["AnimState_1", "AnimBeginTransBtn", "AnimState_2", "AnimSSMRule_0", "AnimSSMRuleOp_1", "AnimSSMCommitLink"] {
        command(id, &mut state, &mut app)?;
    }
    let authored = snapshot(&state, &app)?;
    if doc::controller_history_lengths(&state) != Some((1, 0)) || authored.edges.len() != original.edges.len() + 1
        || authored.edges.last().and_then(|edge| edge.condition.as_ref()).is_none_or(|condition| condition.param != "EnterA" || condition.op != me_anim::controller::ConditionOp::IfFalse) {
        return Err("creating a configured edge did not commit exactly once".into());
    }
    if !doc::key(KeyCode::KeyZ, true, &mut state, &mut app) || snapshot(&state, &app)?.edges != original.edges {
        return Err("Undo did not remove the authored edge".into());
    }
    let tree = graph_capture.layout(&state, &mut app);
    drag_link(&mut input, &tree, &mut state, &mut app, "AnimSSMPort_Entry", "AnimState_2")?;
    if doc::controller_history_lengths(&state) != Some((1, 0)) || snapshot(&state, &app)?.groups.iter().find(|group| group.id == 6).and_then(|group| group.default_leaf) != Some(3) {
        return Err("Entry drag did not set A2 as the default in one transaction".into());
    }
    if !doc::key(KeyCode::KeyZ, true, &mut state, &mut app) || snapshot(&state, &app)?.groups != original.groups {
        return Err("Undo did not restore the original group entry".into());
    }
    command("AnimSSMRoot", &mut state, &mut app)?;
    let replay = Replay::for_scene(Path::new(scene))?[0];
    let edit_view = (state.animator2d.graph.group, state.animator2d.graph.selection, state.tools.anim_pan);
    start(replay, &mut state, &mut app)?;
    command("Win_Animator", &mut state, &mut app)?;
    let owner = state.inspected_entity().ok_or("missing fixture owner")?;
    let first_step = state.play_step_count;
    for (step, trigger) in [(1, "EnterA"), (2, "NextA"), (3, "EnterB"), (4, "Finish")] {
        let view_before_step = (state.animator2d.graph.group, state.animator2d.graph.selection, state.tools.anim_pan);
        app.world.resource_mut::<AnimationRuntime2D>().animator_mut(owner).ok_or("missing runtime Controller")?.fire_trigger(trigger);
        state.step_play_frame(&mut app);
        if !state.is_paused || state.play_step_count != first_step + step { return Err(format!("F{step} did not advance exactly one paused step")); }
        if (state.animator2d.graph.group, state.animator2d.graph.selection, state.tools.anim_pan) != view_before_step {
            return Err(format!("F{step} changed the inspected graph view"));
        }
        if step >= 3 {
            let frame = app.world.resource::<AnimationRuntime2D>().animator_fixed_frame(owner).ok_or("missing fixed frame")?;
            let active = frame.transition.active.ok_or("missing active transition")?;
            let expected = if step == 3 { (4, 2, false) } else { (5, 3, true) };
            if (frame.leaf_id.unwrap_or_default(), active.transition_index, active.source_is_frozen) != expected {
                return Err(format!("F{step} has incorrect active route"));
            }
            let (active_id, source_group) = if step == 3 { (10, 6) } else { (11, 7) };
            for (view, cmd) in [("root", "AnimSSMRoot".to_owned()), ("source", format!("AnimSSMOpen_{source_group}"))] {
                command(&cmd, &mut state, &mut app)?;
                let tree = graph_capture.layout(&state, &mut app);
                let highlighted: Vec<_> = tree.iter().filter_map(|(_, node)| match &node.kind {
                    WidgetKind::Button { label, .. } if label.ends_with('%') => node.name.strip_prefix("AnimSSMEdge_")?.parse::<u64>().ok(),
                    _ => None,
                }).collect();
                if highlighted != [active_id] {
                    return Err(format!("F{step} {view} expected active edge {active_id}, got {highlighted:?}"));
                }
                if step == 4 && workspace::find_rect(&tree, "AnimSSMFrozenSource").is_none() {
                    return Err("F4 did not label the frozen source".into());
                }
                if step == 4 && view == "root" {
                    let badge = |id| workspace::find_rect(&tree, id).ok_or_else(|| format!("missing F4 badge {id}"));
                    let (forward, reverse) = (badge("AnimSSMEdge_11")?, badge("AnimSSMEdge_12")?);
                    if forward.x + forward.width + 3.0 > reverse.x && reverse.x + reverse.width + 3.0 > forward.x
                        && forward.y + forward.height + 3.0 > reverse.y && reverse.y + reverse.height + 3.0 > forward.y {
                        return Err(format!("F4 reverse badges have less than 3 px separation: {forward:?} / {reverse:?}"));
                    }
                }
                graph_capture.frame(&format!("ssm-08c-f{step}-{view}"), &state, &mut app)?;
            }
            if step == 3 {
                let tree = graph_capture.layout(&state, &mut app);
                click_ssm(&mut input, &tree, &mut state, &mut app, "AnimSSMLocate")?;
                let tree = graph_capture.layout(&state, &mut app);
                if state.animator2d.graph.group != Some(7) || state.animator2d.graph.selection != Some(Selection::Node(GraphEntry2D::Leaf(4)))
                    || workspace::find_rect(&tree, "AnimState_3::prog").is_none() {
                    return Err("F3 Locate Current State did not reveal active B1 in the target subgraph".into());
                }
                graph_capture.frame("ssm-08c-f3-target", &state, &mut app)?;
                command("PauseButton", &mut state, &mut app)?;
                if state.is_paused { return Err("Pause button did not resume Play".into()); }
                command("PauseButton", &mut state, &mut app)?;
                graph_capture.layout(&state, &mut app);
                let frame = app.world.resource::<AnimationRuntime2D>().animator_fixed_frame(owner).ok_or("Pause cleared the F3 frame")?;
                if !state.is_paused || state.play_step_count != first_step + step || frame.leaf_id != Some(4)
                    || frame.raw_tick != Some(0.0) || frame.transition.active.is_none_or(|edge| edge.transition_index != 2) {
                    return Err("Pause did not hold the F3 route and phase".into());
                }
            }
        }
    }
    state.exit_play_mode(&mut app);
    if (state.animator2d.graph.group, state.animator2d.graph.selection, state.tools.anim_pan) != edit_view {
        return Err("Stop did not restore the authored graph view".into());
    }
    start(replay, &mut state, &mut app)?;
    let owner = state.inspected_entity().ok_or("missing fixture owner after replay restart")?;
    let initial = app.world.resource::<AnimationRuntime2D>().animator_fixed_frame(owner).ok_or("missing replay restart F0")?;
    if initial.leaf_id != Some(1) || initial.raw_tick != Some(0.0) || initial.transition.active.is_some() {
        return Err("restart did not reset to root Entry at tick 0".into());
    }
    state.exit_play_mode(&mut app);
    let result = json!({"case": "SSM-08", "sidebar_width": 200, "groups": original.groups.iter().map(|group| group.id).collect::<Vec<_>>(),
        "edges": original.edges.iter().map(|edge| edge.id).collect::<Vec<_>>(), "delete_cancel": true, "undo_redo_reopen": true,
        "keyboard_actions": ["source", "target", "confirm", "cancel"], "double_click_and_alt_up": true, "delete_preview_rows": 7,
        "reverse_edges": [11, 12], "f4_badge_gap_min_px": 3, "f3_located_leaf": 4, "invalid_direct_route": true,
        "invalid_pointer_connection": true, "entry_drag_undo": true, "play_steps": [3, 4], "pause_and_single_step": true, "stop_reenter": true});
    fs::write(output.join("ssm-08.json"), serde_json::to_vec_pretty(&result).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
    Ok(())
}
