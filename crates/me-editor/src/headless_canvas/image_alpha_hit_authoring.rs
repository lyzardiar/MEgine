//! AH-07 through the real dock, pointer, keyboard and scene authoring routes.

use super::authoring_input::{bounds, fully_visible, position_field, rect};
use super::auto_layout::{center, click, history, key, label, node, redo, select, undo};
use super::content_fit::{set_inspector_width, set_narrow_inspector};
use super::{Verification, VerifyResult};
use crate::controls_ctx::hover_name;
use crate::inspector_image_fill::alpha::{LOCK_REASON, RANGE_ERROR, SOURCE_WARNING};
use crate::inspector_image_fill_actions::{DRAW_MODE, alpha::{DEFAULT_THRESHOLD, FIELD, NUMBER, OVERRIDE, PICK, REVERT}};
use crate::state::FocusedInput;
use crate::workspace::find_rect;
use me_asset::{AssetMeta, ImporterKind};
use me_base::Vec3;
use me_ecs::{Entity, LocalTransform, ParentEntity, World};
use me_scene::{CanvasScaleMode, PrefabAsset, PrefabInstanceNode, PrefabSourceRef, RectTransform, SceneName, UiCanvas, UiImage, capture_scene_document, instantiate_linked_prefab};
use me_ui::{UiRect, WidgetKind};
use me_ui_bridge::{CanvasMaskAssets, CanvasRuntime};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

pub(super) const FLAG: &str = "--verify-canvas-image-alpha-hit-authoring";
const WINDOW: [u32; 2] = [880, 640];
const IMAGE: &str = "Alpha Image";
const SCENE: &str = "assets/ImageAlphaAuthoring.mscene.ron";
const PREFAB: &str = "assets/ImageAlphaAuthoring.prefab.ron";
const SPRITE: &str = "assets/textures/LoosePoint.png";
const RAYCAST: &str = "UiImgRaycastToggle";

pub(crate) fn verify(output: &Path, capture: bool) -> VerifyResult {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().name("canvas-image-alpha-hit-authoring".into()).stack_size(8 * 1024 * 1024);
        let result = worker.spawn_scoped(scope, || verify_replay(output, capture).map_err(|err| err.to_string()))?.join().map_err(|_| "Image Alpha authoring worker panicked")?;
        result.map_err(Into::into)
    })
}

fn verify_replay(output: &Path, capture: bool) -> VerifyResult {
    fs::create_dir_all(output)?;
    let output = output.canonicalize()?;
    let mut checks = Vec::new();
    let mut frames = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(&output, &mut checks, capture.then_some(&mut frames)))).unwrap_or_else(|error| {
        let reason = error.downcast_ref::<String>().map(String::as_str).or_else(|| error.downcast_ref::<&str>().copied()).unwrap_or("authoring assertion failed");
        Err(reason.to_owned().into())
    });
    let bytes = serde_json::to_vec_pretty(&json!({ "case": "AH-07", "window": WINDOW, "inspector_target_px": [360, 200], "checks": checks, "frames": frames,
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err().map(ToString::to_string) }))?;
    let report = output.join("editor-authoring-report.json");
    fs::write(&report, &bytes)?;
    println!("Image Alpha authoring BLAKE3={} ({})", blake3::hash(&bytes), report.display());
    result
}

fn fixture(project: &Path) -> Result<Verification, Box<dyn std::error::Error>> {
    fs::create_dir_all(project.join("assets"))?;
    let mut source = World::new();
    source.spawn((SceneName(IMAGE.into()), LocalTransform::IDENTITY, RectTransform { size_delta: [80.0, 80.0], ..Default::default() },
        UiImage { sprite_path: SPRITE.into(), sprite_slice_id: 1, ..Default::default() }));
    let scene = capture_scene_document(&mut source, IMAGE);
    let prefab = PrefabAsset { schema_version: scene.schema_version, name: scene.name, entities: scene.entities };
    let meta = AssetMeta::for_path(PREFAB, ImporterKind::Prefab);
    fs::write(project.join(PREFAB), ron::ser::to_string(&prefab)?)?;
    meta.write(&project.join(PREFAB))?;

    let mut editor = Verification::with_dimensions(project, WINDOW)?;
    editor.state.new_2d_scene(&mut editor.app);
    let world = &mut editor.app.world;
    let canvas = world.spawn((SceneName("Canvas".into()), UiCanvas { pixel_perfect: false, ..Default::default() },
        me_scene::CanvasScaler { scale_mode: CanvasScaleMode::ConstantPixelSize, ..Default::default() })).id();
    let owner = instantiate_linked_prefab(world, &prefab, PrefabSourceRef { guid: Some(meta.guid), path: PREFAB.into() }, Vec3::ZERO)?[0];
    world.entity_mut(owner).insert(ParentEntity(canvas));
    let path = project.join(SCENE);
    crate::scene_document::save_scene_document(&path, SCENE, &capture_scene_document(world, "Image Alpha authoring"))?;
    editor.state.open_scene_document(&path, &mut editor.app)?;
    Ok(editor)
}

fn replay(output: &Path, checks: &mut Vec<Value>, mut frames: Option<&mut Vec<Value>>) -> VerifyResult {
    let project = output.join(format!("project-{}", std::process::id()));
    let mut editor = fixture(&project)?;
    let mut capture = |editor: &mut Verification, step, control| -> VerifyResult {
        if let Some(frames) = frames.as_deref_mut() { frames.push(capture_inspector(editor, output, step, control)?); }
        Ok(())
    };
    let owner = select(&mut editor, IMAGE);
    let link = editor.app.world.get::<PrefabInstanceNode>(owner).unwrap();
    assert_eq!(link.instance_root, owner, "fixture Prefab root must resolve after reopening");
    assert_eq!(Some(link.instance_root_id), me_scene::scene_record_id(&editor.app.world, owner));
    verify_wide_inspector(&mut editor, owner, checks);
    set_narrow_inspector(&mut editor);
    let base = history(&editor).undo_len();
    expect(&editor, owner, None, base);
    reveal(&mut editor, PICK);
    let tree = editor.tree();
    assert!(find_rect(&tree, NUMBER).is_none());
    assert!(rect(&tree, RAYCAST).y < rect(&tree, &format!("{PICK}Row::lbl")).y);
    assert!(rect(&tree, &format!("{PICK}Row::lbl")).y < rect(&tree, PICK).y);
    assert_eq!(label(&tree, &format!("{PICK}::lbl")), "Rectangle");
    capture(&mut editor, "rectangle", PICK)?;
    click(&mut editor, PICK);
    let tree = editor.tree();
    assert_shape_menu(&tree, 0);
    tap(&mut editor, KeyCode::Escape);
    expect(&editor, owner, None, base);
    tap(&mut editor, KeyCode::Enter);
    tap(&mut editor, KeyCode::ArrowDown);
    tap(&mut editor, KeyCode::Enter);
    expect(&editor, owner, Some(DEFAULT_THRESHOLD), base + 1);
    let tree = editor.tree();
    assert_eq!(label(&tree, &format!("{PICK}::lbl")), "Sprite Alpha");
    assert!(rect(&tree, "UiImgAlphaThresholdRow::lbl").y < rect(&tree, NUMBER).y);
    checks.push(json!({ "step": "keyboard_enable", "shape": bounds(rect(&tree, PICK)), "threshold": bounds(rect(&tree, NUMBER)), "width": rect(&tree, "InspectorBody").width, "undo_delta": 1 }));
    capture(&mut editor, "keyboard_enable", NUMBER)?;
    pick(&mut editor, PICK, 1);
    expect(&editor, owner, Some(DEFAULT_THRESHOLD), base + 1);

    tap(&mut editor, KeyCode::Tab);
    assert_eq!(crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).as_deref(), Some(NUMBER));
    key(&mut editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(crate::inspector_panel::prefab::prefab_ops::keyboard_target(&editor.state).as_deref(), Some(PICK));
    tap(&mut editor, KeyCode::Tab);
    tap(&mut editor, KeyCode::Enter);
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    assert_eq!(node(&editor.tree(), NUMBER).style.border_color, crate::theme_ext::pk::PINK);
    checks.push(json!({ "step": "prefab_keyboard_focus", "tab": NUMBER, "shift_tab": PICK, "enter_focus": "InspectorCanvas", "visible": true }));
    editor.controls.handle_ime_commit("0.625", &mut editor.state);
    tap(&mut editor, KeyCode::Enter);
    expect(&editor, owner, Some(0.625), base + 2);
    draft(&mut editor, "0.625");
    tap(&mut editor, KeyCode::Enter);
    expect(&editor, owner, Some(0.625), base + 2);
    draft(&mut editor, "0.75");
    tap(&mut editor, KeyCode::Escape);
    expect(&editor, owner, Some(0.625), base + 2);
    for invalid in ["NaN", "-0.1", "1.00000001", "invalid"] {
        draft(&mut editor, invalid);
        tap(&mut editor, KeyCode::Enter);
        expect(&editor, owner, Some(0.625), base + 2);
        assert!(find_rect(&editor.tree(), RANGE_ERROR).is_some(), "invalid draft {invalid}");
        reveal(&mut editor, RANGE_ERROR);
        if invalid == "NaN" { capture(&mut editor, "invalid_threshold", RANGE_ERROR)?; }
        tap(&mut editor, KeyCode::Escape);
        assert!(find_rect(&editor.tree(), RANGE_ERROR).is_none());
    }
    draft(&mut editor, "-0");
    tap(&mut editor, KeyCode::Enter);
    expect(&editor, owner, Some(0.0), base + 3);
    assert_eq!(threshold(&editor, owner).unwrap().to_bits(), 0);
    undo(&mut editor);
    expect(&editor, owner, Some(0.625), base + 2);
    redo(&mut editor);
    expect(&editor, owner, Some(0.0), base + 3);
    checks.push(json!({ "step": "draft_history", "invalid_edits": 4, "same_mode_delta": 0, "same_value_delta": 0, "escape_delta": 0, "negative_zero_bits": 0, "undo_redo": true }));

    draft(&mut editor, "0.9");
    reveal(&mut editor, RAYCAST);
    click(&mut editor, RAYCAST);
    locked(&mut editor, owner, base + 4, "Raycast Target");
    capture(&mut editor, "raycast_locked", LOCK_REASON)?;
    reveal(&mut editor, RAYCAST);
    click(&mut editor, RAYCAST);
    pick(&mut editor, DRAW_MODE, 3);
    locked(&mut editor, owner, base + 6, "Filled");
    capture(&mut editor, "filled_locked", LOCK_REASON)?;
    pick(&mut editor, DRAW_MODE, 0);
    expect(&editor, owner, Some(0.0), base + 7);
    checks.push(json!({ "step": "locks", "raycast_off": true, "filled": true, "retained_threshold": 0.0 }));

    sync(&mut editor);
    assert!(CanvasMaskAssets::image_alpha(&editor.app.world, image(&editor, owner)).is_err());
    assert!(editor.app.world.resource::<CanvasRuntime>().frame().image_alpha_source(owner).is_some_and(|source| source.is_err()));
    assert!(find_rect(&editor.tree(), SOURCE_WARNING).is_some());
    capture(&mut editor, "source_missing", SOURCE_WARNING)?;
    fs::create_dir_all(project.join(SPRITE).parent().unwrap())?;
    fs::write(project.join(SPRITE), include_bytes!("../../../../assets/canvas-image-alpha-hit/assets/textures/LoosePoint.png"))?;
    fs::write(project.join(format!("{SPRITE}.meta")), include_bytes!("../../../../assets/canvas-image-alpha-hit/assets/textures/LoosePoint.png.meta"))?;
    sync(&mut editor);
    assert!(editor.app.world.resource::<CanvasRuntime>().frame().image_alpha_source(owner).is_some_and(|source| source.is_ok()));
    assert!(find_rect(&editor.tree(), SOURCE_WARNING).is_none());
    expect(&editor, owner, Some(0.0), base + 7);
    checks.push(json!({ "step": "sprite_recovery", "missing_warning": true, "warning_cleared": true, "undo_delta": 0 }));
    capture(&mut editor, "sprite_recovery", NUMBER)?;

    pick(&mut editor, PICK, 0);
    expect(&editor, owner, None, base + 8);
    undo(&mut editor);
    expect(&editor, owner, Some(0.0), base + 7);
    assert_eq!(editor.app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.iter().map(String::as_str).collect::<Vec<_>>(), [OVERRIDE]);
    reveal(&mut editor, REVERT);
    click(&mut editor, REVERT);
    assert!(threshold(&editor, owner).is_none(), "Prefab Alpha revert failed: {}", editor.state.status_message);
    expect(&editor, owner, None, base + 8);
    assert!(editor.app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.is_empty());
    undo(&mut editor);
    expect(&editor, owner, Some(0.0), base + 7);
    redo(&mut editor);
    expect(&editor, owner, None, base + 8);
    undo(&mut editor);
    key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    assert!(!editor.state.scene_dirty);
    editor.state.open_scene_document(&project.join(SCENE), &mut editor.app)?;
    let owner = editor.entity(IMAGE);
    assert_eq!(threshold(&editor, owner).unwrap().to_bits(), 0);
    assert!(editor.app.world.get::<PrefabInstanceNode>(owner).unwrap().overridden_fields.contains(OVERRIDE));
    checks.push(json!({ "step": "prefab_revert_save_reopen", "field": OVERRIDE, "restored_none": true, "saved_threshold": 0.0 }));
    Ok(())
}

fn verify_wide_inspector(editor: &mut Verification, owner: Entity, checks: &mut Vec<Value>) {
    set_inspector_width(editor, 360.0);
    let base = history(editor).undo_len();
    reveal(editor, PICK);
    let tree = editor.tree();
    assert_eq!(label(&tree, &format!("{PICK}::lbl")), "Rectangle");
    assert!(find_rect(&tree, NUMBER).is_none());
    click(editor, PICK);
    tap(editor, KeyCode::Escape);
    tap(editor, KeyCode::Space);
    let tree = editor.tree();
    assert_shape_menu(&tree, 0);
    tap(editor, KeyCode::ArrowDown);
    assert_shape_menu(&editor.tree(), 1);
    tap(editor, KeyCode::Space);
    expect(editor, owner, Some(DEFAULT_THRESHOLD), base + 1);
    tap(editor, KeyCode::Tab);
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let shape = rect(&tree, PICK);
    let threshold = rect(&tree, NUMBER);
    for (control, caption) in [(shape, rect(&tree, &format!("{PICK}Row::lbl"))), (threshold, rect(&tree, "UiImgAlphaThresholdRow::lbl"))] {
        assert!((caption.width - 96.0).abs() < 1.0);
        assert!((control.x - caption.x - caption.width - 8.0).abs() < 1.0);
        assert!((center(control)[1] - center(caption)[1]).abs() < 1.0);
        assert!((control.height - 24.0).abs() < 1.0);
    }
    assert_eq!(node(&tree, NUMBER).style.border_color, crate::theme_ext::pk::PINK);
    undo(editor);
    expect(editor, owner, None, base);
    checks.push(json!({ "step": "wide_keyboard_layout", "width": body.width, "shape": bounds(shape), "threshold": bounds(threshold), "undo_delta": 0 }));
}

fn capture_inspector(editor: &mut Verification, output: &Path, step: &str, control: &str) -> Result<Value, Box<dyn std::error::Error>> {
    reveal(editor, control);
    let tree = editor.tree();
    let body = rect(&tree, "InspectorBody");
    let field = rect(&tree, control);
    assert!((200.0..=201.0).contains(&body.width), "AH-07 Inspector width {}", body.width);
    assert!(field.y >= body.y && field.y + field.height <= body.y + body.height, "AH-07 {control} is vertically clipped");
    let file = format!("AH-07-{step}.png");
    let path = output.join(&file);
    let frame = editor.capture_tree(&tree, None, &path)?;
    Ok(json!({"step": step, "png": file, "size": [frame.width(), frame.height()], "inspector_xywh": bounds(body),
        "control_xywh": bounds(field), "blake3": me_ui_bridge::canvas_alpha_hit_replay::fingerprint(&path)?}))
}

fn sync(editor: &mut Verification) {
    editor.compositor.canvas.sync_mask_assets(&mut editor.app, &mut editor.state, &mut editor.compositor.scene_renderer);
    let slot = UiRect { x: 0.0, y: 0.0, width: 320.0, height: 180.0 };
    let view = crate::game_input::sync_game_view(&mut editor.app, &editor.state, slot).1;
    editor.app.world.resource_scope(|world, mut runtime: me_ecs::Mut<CanvasRuntime>| crate::game_input::layout_game_canvas(world, &mut runtime, view));
}

fn locked(editor: &mut Verification, owner: Entity, depth: usize, reason: &str) {
    reveal(editor, NUMBER);
    let tree = editor.tree();
    assert!(label(&tree, LOCK_REASON).contains(reason));
    assert_eq!(label(&tree, &format!("{NUMBER}::Value")), "0");
    assert!(matches!(node(&tree, PICK).kind, WidgetKind::Panel) && matches!(node(&tree, NUMBER).kind, WidgetKind::Panel));
    assert!(!editor.state.canvas_tab_order.borrow().1.iter().any(|(id, _)| matches!(id.as_str(), FIELD | PICK)));
    assert!(!editor.state.prefab_ui.tab_order.borrow().iter().any(|id| matches!(id.as_str(), NUMBER | PICK)));
    editor.click_position(center(rect(&tree, NUMBER)));
    assert_ne!(editor.state.focused_input, FocusedInput::InspectorCanvas);
    expect(editor, owner, Some(0.0), depth);
}

fn draft(editor: &mut Verification, text: &str) {
    reveal(editor, NUMBER);
    click(editor, NUMBER);
    assert_eq!(editor.state.numeric_field.as_deref(), Some(FIELD));
    editor.controls.handle_ime_commit(text, &mut editor.state);
}

fn tap(editor: &mut Verification, code: KeyCode) { key(editor, code, ModifiersState::empty()); }
fn option(id: &str, index: usize) -> String { format!("CanvasPick_{id}_{index}") }
fn image(editor: &Verification, owner: Entity) -> &UiImage { editor.app.world.get::<UiImage>(owner).unwrap() }
fn threshold(editor: &Verification, owner: Entity) -> Option<f32> { image(editor, owner).alpha_hit_threshold }

#[track_caller]
fn expect(editor: &Verification, owner: Entity, value: Option<f32>, depth: usize) {
    assert_eq!(threshold(editor, owner), value, "authored threshold");
    assert_eq!(history(editor).undo_len(), depth, "undo depth for threshold {value:?}");
}

fn reveal(editor: &mut Verification, id: &str) {
    if !fully_visible(&editor.tree(), id) { position_field(editor, id, 96.0); }
    assert!(fully_visible(&editor.tree(), id), "{id} not fully visible");
}

fn assert_clickable(tree: &me_ui::UiTree, id: &str) {
    let [x, y] = center(rect(tree, id));
    assert_eq!(hover_name(tree, x, y), id, "{id} pointer target");
}

fn assert_shape_menu(tree: &me_ui::UiTree, focus: usize) {
    let body = rect(tree, "InspectorBody");
    let menu = rect(tree, "ActivePopoverMenu");
    assert!(menu.x >= body.x && menu.x + menu.width <= body.x + body.width);
    assert!(menu.y >= body.y && menu.y + menu.height <= body.y + body.height);
    for (index, title) in ["Rectangle", "Sprite Alpha"].into_iter().enumerate() {
        let id = option(PICK, index);
        assert_clickable(tree, &id);
        assert_eq!(label(tree, &format!("ActivePopoverMenu_{index}::lbl")), title);
        assert_eq!(node(tree, &id).style.border_width, if index == focus { 1.0 } else { 0.0 });
    }
}

fn pick(editor: &mut Verification, id: &str, index: usize) {
    reveal(editor, id);
    click(editor, id);
    click(editor, &option(id, index));
}

#[cfg(test)]
#[test]
#[ignore = "native Editor replay with a headless GPU"]
fn actual_input() {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/docs-artifacts/subtask_835bc6c6");
    verify(&output, false).unwrap();
}
