//! MS-06 authoring replay through the native Inspector and scene document routes.

use super::authoring_input::{bounds, fully_visible, game_frame, inspector_clip, position_field, rect};
use super::auto_layout::{center, click, history, key, label, node, redo, select, undo};
use super::content_fit::set_narrow_inspector;
use super::{Verification, VerifyResult};
use crate::controls_ctx::hover_name;
use crate::game_input::{GameViewportMetrics, sync_game_view};
use crate::inspector_canvas_control_actions::{PADDING, SOFTNESS};
use crate::scene_document::save_scene_document;
use crate::state::{FocusedInput, GameAspect};
use me_render::{AntiAliasingMode, RenderPipelineAsset};
use me_scene::{CanvasScaleMode, RectMask2D, SceneAsset, UiImage, UiLayoutElement, load_scene_ron};
use me_ui::{UiRect, WidgetKind, rect_layout::{contains_pixel, intersect_rect}};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::{event::ElementState, keyboard::{KeyCode, ModifiersState}};

pub(super) const FLAG: &str = "--verify-canvas-rect-mask-softness-authoring";
const WINDOW: [u32; 2] = [880, 640];
const DPI: f32 = 1.0;
const SOURCE: &str = "assets/canvas-mask-scroll-input/scenes/Main.mscene.ron";
const FIXTURE: &str = "assets/RectMaskSoftnessFixture.mscene.ron";
const SCENE: &str = "assets/RectMaskSoftnessAuthoring.mscene.ron";
const TARGET: &str = "Outer_Mask";
const REPORT: &str = "editor-authoring-report.json";
const X: &str = SOFTNESS[0];
const Y: &str = SOFTNESS[1];

pub(crate) fn verify(output: &Path) -> VerifyResult {
    verify_mode(output, true)
}

pub(super) fn verify_authoring_only(output: &Path) -> VerifyResult {
    verify_mode(output, false)
}

fn verify_mode(output: &Path, include_frames: bool) -> VerifyResult {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-rect-mask-softness-authoring".into()).stack_size(8 * 1024 * 1024);
        worker.spawn_scoped(scope, || verify_replay(output, include_frames).map_err(|err| err.to_string()))?.join().map_err(|_| "RectMask2D authoring worker panicked")??;
        Ok(())
    })
}

fn verify_replay(output: &Path, include_frames: bool) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let mut checks = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(&output, include_frames, &mut checks))).unwrap_or_else(|panic| {
        let reason = panic.downcast_ref::<String>().map(String::as_str).or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("authoring assertion failed");
        Err(reason.to_owned().into())
    });
    let report = json!({ "case": "MS-06", "window": WINDOW, "inspector_target_px": 200, "dpi_scale": DPI, "canvas_mode": "ScreenSpaceOverlay", "frame_checks": include_frames,
        "fixture_source": SOURCE, "fixture": format!("authoring-project/{FIXTURE}"), "checks": checks,
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err().map(ToString::to_string) });
    let bytes = serde_json::to_vec_pretty(&report)?;
    fs::write(output.join(REPORT), &bytes)?;
    println!("RectMask2D Softness authoring BLAKE3={} ({})", blake3::hash(&bytes), output.join(REPORT).display());
    result
}

fn fixture() -> Result<SceneAsset, Box<dyn std::error::Error>> {
    let mut scene = load_scene_ron(Path::new(SOURCE))?;
    scene.entities.retain(|e| matches!(e.name.as_str(), "Main Camera 2D" | "Canvas" | TARGET | "Underlay_StripBtn"));
    // These sections supply enough Inspector scroll travel to partially hide a softness field.
    let scroll = me_scene::SerializedScrollRect { enabled: false, ..Default::default() };
    let mask_id = scene.entities.iter().find(|e| e.name == TARGET).unwrap().stable_id;
    for record in &mut scene.entities {
        match record.name.as_str() {
            "Main Camera 2D" => record.camera.as_mut().unwrap().clear_color = [0.0, 0.0, 0.0, 1.0],
            "Canvas" => {
                let canvas = record.ui_canvas.as_mut().unwrap();
                canvas.pixel_perfect = false;
                canvas.scale_mode = CanvasScaleMode::ConstantPixelSize;
            }
            TARGET => {
                let transform = record.rect_transform.as_mut().unwrap();
                transform.anchored_position = [40.0, -32.0];
                transform.size_delta = [64.0, 48.0];
                record.ui_rect_mask_2d = Some(RectMask2D::default());
                record.ui_scroll_rect = Some(scroll.clone());
                record.layout_element = Some(UiLayoutElement::default());
            }
            _ => {
                record.parent_id = Some(mask_id);
                let transform = record.rect_transform.as_mut().unwrap();
                transform.anchored_position = [-16.0, 16.0];
                transform.size_delta = [96.0, 80.0];
                record.ui_image = Some(UiImage { color: [1.0; 4], ..Default::default() });
                record.ui_button = None;
            }
        }
    }
    Ok(scene)
}

fn replay(output: &Path, include_frames: bool, checks: &mut Vec<Value>) -> VerifyResult {
    let project = output.join("authoring-project");
    let frames = include_frames.then_some(output);
    let path = project.join(SCENE);
    let scene = fixture()?;
    let fixture_path = project.join(FIXTURE);
    save_scene_document(&fixture_path, FIXTURE, &scene)?;
    save_scene_document(&path, SCENE, &scene)?;
    let legacy = write_legacy_archives(&project, &scene)?;
    checks.push(json!({ "step": "fixture", "initial_scene_blake3": blake3::hash(&fs::read(fixture_path)?).to_string() }));
    let mut editor = Verification::with_dimensions(&project, WINDOW)?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    let texture_limit = editor.gpu.device.limits().max_texture_dimension_2d;
    editor.app.world.insert_resource(GameViewportMetrics { texture_limit, dpi_scale: DPI });
    let pipeline = editor.app.world.resource_mut::<RenderPipelineAsset>().into_inner();
    pipeline.render_scale = 1.0;
    pipeline.anti_aliasing = AntiAliasingMode::Disabled;
    editor.state.game_aspect = GameAspect::Free;
    editor.state.game_maximize_on_play = false;
    if !editor.state.scene_is_2d { click(&mut editor, "Scene2DBtn"); }
    select(&mut editor, TARGET);
    editor.state.set_rect_tool(true);
    set_narrow_inspector(&mut editor);
    let base = history(&editor).undo_len();
    check_state(&mut editor, checks, "initial", [0, 0], base, 0);
    probe_inspector(&mut editor, frames, checks)?;
    let hard = record_game(&mut editor, frames, checks, "hard-edge")?;

    edit(&mut editor, X, "9");
    tap(&mut editor, KeyCode::Enter);
    check_state(&mut editor, checks, "confirm X", [9, 0], base + 1, 1);
    let x_only = record_game(&mut editor, frames, checks, "x-confirmed")?;
    edit(&mut editor, Y, "9");
    tap(&mut editor, KeyCode::Enter);
    check_state(&mut editor, checks, "confirm Y", [9, 9], base + 2, 1);
    let both = record_game(&mut editor, frames, checks, "y-confirmed")?;
    if include_frames {
        assert_ne!(hard, x_only, "X confirmation changes the hard edge");
        assert_ne!(x_only, both, "Y confirmation adds Y softness");
    }

    let end = drag_preview(&mut editor, checks, base + 2);
    capture(&mut editor, frames, checks, "dragging")?;
    let preview = record_game(&mut editor, frames, checks, "dragging")?;
    if include_frames { assert_ne!(preview, both, "drag preview changes the Game frame before release"); }
    editor.pointer(end, ElementState::Released);
    check_state(&mut editor, checks, "drag release", [15, 9], base + 3, 1);
    assert_eq!(record_game(&mut editor, frames, checks, "drag-committed")?, preview);

    undo(&mut editor);
    check_state(&mut editor, checks, "Undo drag", [9, 9], base + 2, -1);
    assert_eq!(record_game(&mut editor, frames, checks, "undo-drag")?, both);
    undo(&mut editor);
    check_state(&mut editor, checks, "Undo Y", [9, 0], base + 1, -1);
    assert_eq!(record_game(&mut editor, frames, checks, "undo-y")?, x_only);
    redo(&mut editor);
    check_state(&mut editor, checks, "Redo Y", [9, 9], base + 2, 1);
    assert_eq!(record_game(&mut editor, frames, checks, "redo-y")?, both);

    let pending = history(&editor).redo_labels();
    cancel_edits(&mut editor, frames, checks, base + 2)?;
    assert_eq!(record_game(&mut editor, frames, checks, "canceled")?, both);
    assert_eq!(history(&editor).redo_labels(), pending, "zero-Undo paths preserve Redo");
    play_stop(&mut editor, frames, checks, base + 2)?;
    assert_eq!(record_game(&mut editor, frames, checks, "stopped")?, both);
    redo(&mut editor);
    check_state(&mut editor, checks, "Redo drag", [15, 9], base + 3, 1);
    assert_eq!(record_game(&mut editor, frames, checks, "redo-drag")?, preview);

    key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty, "Ctrl+S saves the author scene");
    let saved = load_scene_ron(&path)?;
    let bin = "assets/RectMaskSoftnessAuthoring.mscene.bin";
    save_scene_document(&project.join(bin), bin, &saved)?;
    for (step, archive) in [("reopened-ron", SCENE), ("reopened-binary", bin)] {
        reopen(&mut editor, &project, checks, step, archive, [15, 9])?;
        assert_eq!(record_game(&mut editor, frames, checks, step)?, preview);
    }
    for (step, archive, expected, hash) in [
        ("legacy-ron-default", legacy[0], [0, 0], hard), ("legacy-binary-zero", legacy[1], [0, 0], hard),
        ("legacy-ron-nonzero", legacy[2], [9, 0], x_only), ("legacy-binary-nonzero", legacy[3], [9, 0], x_only),
    ] {
        reopen(&mut editor, &project, checks, step, archive, expected)?;
        assert_eq!(record_game(&mut editor, frames, checks, step)?, hash);
    }
    for (step, text, expected, depth) in [("clamp upper bound", "2048", [1024, 0], 1), ("clamp lower bound", "-1", [0, 0], 2)] {
        edit(&mut editor, X, text);
        tap(&mut editor, KeyCode::Enter);
        check_state(&mut editor, checks, step, expected, depth, 1);
    }
    Ok(())
}

fn tap(editor: &mut Verification, code: KeyCode) { key(editor, code, ModifiersState::empty()); }

fn field_focus(editor: &Verification) -> Option<&str> {
    let state = &editor.state;
    if state.focused_input == FocusedInput::InspectorCanvas { state.numeric_field.as_deref() } else { state.canvas_controls.focus.as_deref() }
}

fn focus(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, expected: &str) {
    let tree = editor.tree();
    let drafts = SOFTNESS.map(|id| tree.iter().any(|(_, n)| n.name == format!("{id}::Draft") && matches!(n.kind, WidgetKind::TextInput { focused: true, .. })));
    let outlines = SOFTNESS.map(|id| node(&tree, id).style.border_color == crate::theme_ext::pk::PINK);
    checks.push(json!({ "step": step, "focus": field_focus(editor), "expected_focus": expected, "focused_drafts_xy": drafts, "focused_outlines_xy": outlines, "scroll": editor.state.insp_scroll }));
    assert_eq!(field_focus(editor), Some(expected), "{step}");
    assert_eq!(drafts, SOFTNESS.map(|id| id == expected), "{step} editing caret");
    assert_eq!(outlines, drafts, "{step} focus outline");
    assert!(fully_visible(&tree, expected), "{step} scrolls focused field into view");
}

fn click_point(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, point: [f32; 2], expected: Option<&str>) {
    let tree = editor.tree();
    let hit = hover_name(&tree, point[0], point[1]);
    let raw_hit = tree.hit_test(point[0], point[1]).and_then(|id| tree.get(id)).map(|n| n.name.as_str());
    editor.click_position(point);
    let focused = field_focus(editor).filter(|id| SOFTNESS.contains(id));
    checks.push(json!({ "step": step, "position": point, "raw_hit": raw_hit, "hit": hit, "softness_hits": u8::from(SOFTNESS.contains(&hit.as_str())),
        "focus": focused, "expected": expected, "scroll": editor.state.insp_scroll }));
    assert_eq!(Some(hit.as_str()).filter(|id| SOFTNESS.contains(id)), expected, "{step} hit");
    assert_eq!(focused, expected, "{step} focus");
}

fn record_layout(editor: &mut Verification, checks: &mut Vec<Value>, step: &str) -> [UiRect; 2] {
    let tree = editor.tree();
    let [x, y] = SOFTNESS.map(|id| rect(&tree, id));
    let body = rect(&tree, "InspectorBody");
    checks.push(json!({ "step": step, "inspector_px": body.width, "inspector": bounds(body), "fields_xy": [bounds(x), bounds(y)],
        "clip_xy": SOFTNESS.map(|id| inspector_clip(&tree, id).map(bounds)), "hit_rects_xy": SOFTNESS.map(|id| inspector_clip(&tree, id).and_then(|clip| intersect_rect(rect(&tree, id), clip)).map(bounds)),
        "scroll": editor.state.insp_scroll }));
    [x, y]
}

fn probe_inspector(editor: &mut Verification, output: Option<&Path>, checks: &mut Vec<Value>) -> VerifyResult {
    position_field(editor, X, 72.0);
    let [x, y] = record_layout(editor, checks, "200 px fields");
    let tree = editor.tree();
    let body = node(&tree, "Fold_RectMask2DBody");
    let [left, _, right, _] = body.style.padding_sides();
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(near(rect(&tree, "InspectorBody").width, 200.0), "Inspector measures 200 px");
    assert_eq!([left, right], [8.0; 2], "narrow mask section side padding");
    for (field, value) in SOFTNESS.into_iter().zip([x, y]) {
        assert!(near(value.height, 24.0) && near(value.x, body.computed_rect.x + left) && near(value.width, body.computed_rect.width - left - right), "{field} fills its 24 px row");
        assert!(fully_visible(&tree, field), "{field} entirely inside the Inspector clip");
    }
    assert!(near(y.y - x.y - x.height, 4.0), "X and Y have a 4 px gap");
    capture(editor, output, checks, "default")?;
    for ((id, value), axis_label) in SOFTNESS.into_iter().zip([x, y]).zip(["X", "Y"]) {
        click_point(editor, checks, &format!("{id} center"), center(value), Some(id));
        let tree = editor.tree();
        let axis_id = format!("{id}::Axis");
        let axis = rect(&tree, &axis_id);
        assert_eq!(label(&tree, &axis_id), axis_label);
        click_point(editor, checks, &format!("{id} axis"), center(axis), Some(id));
    }
    click_point(editor, checks, "row gap", [center(x)[0], (x.y + x.height + y.y) * 0.5], None);
    click_point(editor, checks, "1 px beyond field", [x.x - 1.0, center(x)[1]], None);
    position_field(editor, X, 6.0 - x.height);
    let [clipped, _] = record_layout(editor, checks, "wheel clipped field");
    let tree = editor.tree();
    let clip = inspector_clip(&tree, X).unwrap();
    assert!(intersect_rect(clipped, clip).is_some() && !contains_pixel(clip, center(clipped)), "wheel partially clips the X field");
    click_point(editor, checks, "scroll-clipped center", center(clipped), None);
    // The clipped point can land on a neighboring dock tab above the Inspector.
    key(editor, KeyCode::Digit3, ModifiersState::CONTROL);

    position_field(editor, X, 72.0);
    click(editor, X);
    focus(editor, checks, "pointer X", X);
    capture(editor, output, checks, "focus-x")?;
    tap(editor, KeyCode::Tab);
    focus(editor, checks, "Tab X to Y", Y);
    capture(editor, output, checks, "focus-y")?;
    position_field(editor, X, 6.0 - x.height);
    record_layout(editor, checks, "before Shift+Tab to clipped X");
    assert!(!fully_visible(&editor.tree(), X), "X starts clipped before Shift+Tab");
    key(editor, KeyCode::Tab, ModifiersState::SHIFT);
    focus(editor, checks, "Shift+Tab Y to X", X);
    tap(editor, KeyCode::Escape);
    Ok(())
}

fn edit(editor: &mut Verification, field: &str, text: &str) {
    click(editor, field);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(field));
    key(editor, KeyCode::KeyA, ModifiersState::CONTROL);
    editor.controls.handle_ime_commit(text, &mut editor.state);
    assert_eq!(editor.state.numeric_draft, text);
}

fn softness(editor: &mut Verification) -> [u32; 2] {
    let target = editor.entity(TARGET);
    editor.app.world.get::<RectMask2D>(target).unwrap().softness
}

fn check_state(editor: &mut Verification, checks: &mut Vec<Value>, step: &str, expected: [u32; 2], depth: usize, delta: isize) {
    let actual = softness(editor);
    let undo = history(editor).undo_len();
    let prior = depth as isize - delta;
    checks.push(json!({ "step": step, "softness": actual, "expected_softness": expected, "undo_before": prior, "undo_depth": undo,
        "undo_delta": undo as isize - prior, "expected_undo_delta": delta, "redo_depth": history(editor).redo_labels().len(), "focus": field_focus(editor) }));
    assert_eq!(actual, expected, "{step} authored softness");
    assert_eq!(undo, depth, "{step} Undo depth");
    let tree = editor.tree();
    for (id, value) in SOFTNESS.into_iter().zip(expected) {
        if editor.state.numeric_field.as_deref() != Some(id) { assert_eq!(label(&tree, &format!("{id}::Value")), value.to_string(), "{step} {id} display"); }
    }
}

fn drag_preview(editor: &mut Verification, checks: &mut Vec<Value>, depth: usize) -> [f32; 2] {
    position_field(editor, X, 72.0);
    let start = center(rect(&editor.tree(), X));
    checks.push(json!({ "step": "drag pointer path", "field": X, "start": start, "x_offsets": [1, 9, 18] }));
    editor.pointer(start, ElementState::Pressed);
    editor.move_cursor([start[0] + 1.0, start[1]]);
    check_state(editor, checks, "drag below threshold", [9, 9], depth, 0);
    editor.move_cursor([start[0] + 9.0, start[1]]);
    check_state(editor, checks, "drag first move", [12, 9], depth, 0);
    let end = [start[0] + 18.0, start[1]];
    editor.move_cursor(end);
    check_state(editor, checks, "drag second move", [15, 9], depth, 0);
    end
}

fn cancel_edits(editor: &mut Verification, output: Option<&Path>, checks: &mut Vec<Value>, depth: usize) -> VerifyResult {
    for (text, key_code, step) in [("27", KeyCode::Escape, "Escape draft"), ("1.5", KeyCode::Enter, "invalid Enter"), ("9", KeyCode::Enter, "same value Enter")] {
        edit(editor, X, text);
        tap(editor, key_code);
        check_state(editor, checks, step, [9, 9], depth, 0);
        assert_ne!(editor.state.focused_input, FocusedInput::InspectorCanvas, "{step} closes draft");
    }
    edit(editor, Y, "26");
    let y = rect(&editor.tree(), Y);
    click_point(editor, checks, "pointer blur", [y.x - 1.0, center(y)[1]], None);
    check_state(editor, checks, "unconfirmed blur", [9, 9], depth, 0);
    for window_blur in [false, true] {
        let end = drag_preview(editor, checks, depth);
        if window_blur { editor.controls.handle_window_focus_lost(&mut editor.state, &mut editor.app); }
        else { tap(editor, KeyCode::Escape); }
        editor.pointer(end, ElementState::Released);
        check_state(editor, checks, if window_blur { "window blur cancels drag" } else { "Escape cancels drag" }, [9, 9], depth, 0);
    }
    capture(editor, output, checks, "canceled")
}

fn play_stop(editor: &mut Verification, output: Option<&Path>, checks: &mut Vec<Value>, depth: usize) -> VerifyResult {
    let before = (history(editor).undo_labels(), history(editor).redo_labels(), editor.state.scene_dirty);
    click(editor, "PlayButton");
    assert!(editor.state.is_playing);
    let play_depth = history(editor).undo_len();
    let target = editor.entity(TARGET);
    editor.app.world.get_mut::<RectMask2D>(target).unwrap().softness = [3, 4];
    position_field(editor, X, 72.0);
    let fields = record_layout(editor, checks, "Play read-only layout");
    let tree = editor.tree();
    let order = editor.state.canvas_tab_order.borrow().1.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>();
    assert!(!order.iter().any(|id| SOFTNESS.contains(&id.as_str())), "Play removes both fields from Tab order");
    for (id, field) in SOFTNESS.into_iter().zip(fields) {
        assert!(fully_visible(&tree, id));
        click_point(editor, checks, &format!("Play {id} center"), center(field), None);
    }
    let padding = PADDING[3];
    click(editor, padding);
    assert_eq!(field_focus(editor), Some(padding));
    editor.tree();
    tap(editor, KeyCode::Tab);
    let next = field_focus(editor);
    checks.push(json!({ "step": "Play Tab", "previous_focus": padding, "focus": next, "tab_order": order }));
    assert!(next.is_some_and(|id| id != padding && order.iter().any(|field| field == id)), "Play Tab moves to a registered field after Padding");
    tap(editor, KeyCode::Escape);
    check_state(editor, checks, "Play runtime values", [3, 4], play_depth, 0);
    capture(editor, output, checks, "playing-read-only")?;
    record_game(editor, output, checks, "playing")?;
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    let restored = editor.entity(TARGET);
    assert_eq!(editor.state.selected, Some(restored), "Stop restores the author selection");
    assert_eq!((history(editor).undo_labels(), history(editor).redo_labels(), editor.state.scene_dirty), before, "Stop restores author history and dirty flag");
    check_state(editor, checks, "Stop author values", [9, 9], depth, 0);
    position_field(editor, X, 72.0);
    capture(editor, output, checks, "stopped")
}

fn capture(editor: &mut Verification, output: Option<&Path>, checks: &mut Vec<Value>, name: &str) -> VerifyResult {
    let Some(output) = output else { return Ok(()); };
    let file = format!("ms-06-{name}-editor.png");
    let image = editor.capture(&output.join(&file))?;
    assert_eq!(image.dimensions(), (WINDOW[0], WINDOW[1]));
    checks.push(json!({ "step": name, "editor_frame": file, "softness": softness(editor), "focus": field_focus(editor) }));
    Ok(())
}

fn record_game(editor: &mut Verification, output: Option<&Path>, checks: &mut Vec<Value>, name: &str) -> Result<Option<blake3::Hash>, Box<dyn std::error::Error>> {
    let Some(output) = output else { return Ok(None); };
    let file = format!("ms-06-{name}-game.png");
    let frame = game_frame(editor, &output.join(&file))?;
    let hash = blake3::hash(frame.as_raw());
    let authored = softness(editor);
    let slot = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
    let view = sync_game_view(&mut editor.app, &editor.state, slot).1;
    let canvas = me_ui_bridge::layout_frame(&mut editor.app.world, view);
    let target = editor.entity(TARGET);
    let clip = crate::canvas_clip_gizmos::effective_clip(&canvas, &editor.app.world, target).ok_or("missing effective Game mask clip")?;
    let samples = [[39, 56], [40, 56], [44, 56], [72, 36], [44, 36], [72, 56]];
    let rgba = samples.map(|[x, y]| frame.get_pixel(x, y).0);
    checks.push(json!({ "step": name, "game_frame": file, "rgba_blake3": hash.to_string(), "size": [320, 180], "softness": authored,
        "effective_canvas_clip": [clip.min, clip.max], "sample_xy": samples, "sample_rgba": rgba }));
    assert_eq!(rgba[0], [0, 0, 0, 255], "{name} outside the hard edge");
    assert_eq!(rgba[5], [255; 4], "{name} mask interior");
    if let Some(expected) = match authored {
        [0, 0] => Some([255, 255, 255]),
        [9, 0] => Some([188, 255, 188]),
        [9, 9] => Some([188, 188, 137]),
        _ => None,
    } {
        for (actual, expected) in rgba[2..5].iter().zip(expected) {
            assert!(actual[0..3].iter().all(|v| v.abs_diff(expected) <= 1) && actual[3] == 255, "{name}: {actual:?}, expected RGB {expected} and opaque alpha");
        }
    }
    Ok(Some(hash))
}

fn write_legacy_archives(project: &Path, scene: &SceneAsset) -> Result<[&'static str; 4], Box<dyn std::error::Error>> {
    let paths = ["assets/LegacyDefault.mscene.ron", "assets/LegacyZero.mscene.bin", "assets/LegacyNonzero.mscene.ron", "assets/LegacyNonzero.mscene.bin"];
    let mut legacy = scene.clone();
    for (index, relative) in paths.into_iter().enumerate() {
        let target = legacy.entities.iter_mut().find(|record| record.name == TARGET).unwrap();
        target.ui_rect_mask_2d.as_mut().unwrap().softness = if index < 2 { [0, 0] } else { [9, 0] };
        let path = project.join(relative);
        save_scene_document(&path, relative, &legacy)?;
        if index == 0 {
            let ron = fs::read_to_string(&path)?;
            let without_softness = ron.split_inclusive('\n').filter(|line| !line.trim_start().starts_with("softness:")).collect::<String>();
            assert_ne!(ron, without_softness, "legacy RON fixture omits the field");
            fs::write(&path, without_softness)?;
        }
    }
    Ok(paths)
}

fn reopen(editor: &mut Verification, project: &Path, checks: &mut Vec<Value>, step: &str, archive: &str, expected: [u32; 2]) -> VerifyResult {
    let path = project.join(archive);
    let bytes = fs::read(&path)?;
    checks.push(json!({ "step": step, "archive": archive, "blake3": blake3::hash(&bytes).to_string() }));
    if archive.ends_with(".bin") {
        let magic = format!("MSCENE{:02}", me_scene::format::SCENE_SCHEMA_VERSION);
        assert!(bytes.starts_with(magic.as_bytes()), "{archive} uses the current binary archive");
    }
    editor.state.open_scene_document(&path, &mut editor.app)?;
    select(editor, TARGET);
    check_state(editor, checks, step, expected, 0, 0);
    assert_eq!(fs::read(path)?, bytes, "reopening {archive} leaves authored data intact");
    Ok(())
}
