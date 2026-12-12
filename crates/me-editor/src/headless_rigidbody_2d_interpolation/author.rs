//! RI-08 through the production Inspector, Editor input controller and Play snapshot.

use crate::controls_ctx::find_named_rect;
use crate::headless_canvas::{Verification, author_click as click, author_key as key, author_label as label, author_node as node, author_reveal as reveal, author_select as select, set_narrow_inspector};
use crate::physics_2d::interpolation::{INTERPOLATE, NONE, PICK, is_open};
use crate::theme_ext::pk;
use me_app::Time;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_physics::{BodyKind, RigidBody2D, RigidBodyInterpolation2D as Mode};
use me_scene::{TransactionLog, load_scene_ron, scene_record_id};
use me_ui::{FontKind, UiRect, UiTree, WidgetKind};
use serde_json::{Value, json};
use std::{fs, panic::{AssertUnwindSafe, catch_unwind}, path::Path};
use winit::keyboard::{KeyCode, ModifiersState};

const WINDOW: [u32; 2] = [880, 640];
const ACTOR: &str = "RI-08 Actor";
const COLLIDER: &str = "RI-08 Standalone Collider";
const ACTOR_ID: u64 = 101;
const READ_ONLY: &str = "P2Interpolation::readonly";
const FIXTURE: &str = r#"(schema_version: 44, name: "RI-08 authoring", physics_2d: (gravity: (0.0, 0.0)), entities: [
    (stable_id: 101, name: "RI-08 Actor", tag: "", sibling_index: 0, translation: (3.25, -2.5, 0.0),
        rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0),
        rigid_body_2d: Some((kind: Dynamic, linear_velocity: (6.0, 2.0), angular_velocity: 1.25, can_sleep: false)),
        collider_2d: Some((shape: Ball(radius: 0.25)))),
    (stable_id: 102, name: "RI-08 Standalone Collider", tag: "", sibling_index: 1, translation: (30.0, 0.0, 0.0),
        rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0), collider_2d: Some(())),
])"#;

/// Called by the shared Editor candidate's offscreen worker.
pub(super) fn run(output: &Path) -> Result<(), String> {
    fs::create_dir_all(output).map_err(|err| err.to_string())?;
    let output = output.canonicalize().map_err(|err| err.to_string())?;
    let mut checks = Vec::new();
    let result = catch_unwind(AssertUnwindSafe(|| replay(&output, &mut checks))).unwrap_or_else(|panic| {
        Err(panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_else(|| "RI-08 authoring assertion failed".into()))
    });
    let path = output.join("ri-08-authoring.json");
    let document = json!({"case": "RI-08", "window": WINDOW, "inspector_target_px": 200, "checks": checks,
        "exit_code": u8::from(result.is_err()), "error": result.as_ref().err()});
    let bytes = serde_json::to_vec_pretty(&document).map_err(|err| err.to_string())?;
    fs::write(&path, &bytes).map_err(|err| err.to_string())?;
    println!("RI-08 Editor authoring BLAKE3={} ({})", blake3::hash(&bytes), path.display());
    result
}

fn replay(output: &Path, checks: &mut Vec<Value>) -> Result<(), String> {
    let project = output.join("ri-08-project");
    let assets = project.join("assets");
    fs::create_dir_all(&assets).map_err(|err| err.to_string())?;
    let scene = assets.join("RI08.mscene.ron");
    fs::write(&scene, FIXTURE).map_err(|err| err.to_string())?;
    let mut editor = Verification::with_dimensions(&project, WINDOW).map_err(|err| err.to_string())?;
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    select(&mut editor, COLLIDER);
    let tree = editor.tree();
    assert!(find_named_rect(&tree, PICK).is_none() && find_named_rect(&tree, READ_ONLY).is_none(), "standalone Collider2D has no Interpolation");
    select(&mut editor, ACTOR);
    set_narrow_inspector(&mut editor);
    let initial_pose = pose(&mut editor);
    expect(&mut editor, Mode::None, [0, 0], false, true);

    // Establish Inspector focus, then traverse Body Type → Interpolation and open via Enter.
    click(&mut editor, PICK);
    tap(&mut editor, KeyCode::Escape);
    key(&mut editor, KeyCode::Tab, ModifiersState::SHIFT);
    assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some("P2BodyKind"));
    tap(&mut editor, KeyCode::Tab);
    let tree = editor.tree();
    assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some(PICK));
    assert_eq!(node(&tree, PICK).style.border_color, pk::PINK);
    let inspector = rect(&tree, "InspectorBody");
    let field = rect(&tree, PICK);
    let caption = rect(&tree, "P2InterpolationRow::title");
    assert!((200.0..=201.0).contains(&inspector.width) && field.width >= inspector.width - 40.0 && field.height >= 24.0);
    assert!(caption.y + caption.height <= field.y, "caption wraps above the value at 200 px");
    assert!(field.y + field.height <= rect(&tree, "P2GravityScaleRow::title").y, "Interpolation follows Body Type before numeric fields");
    checks.push(json!({"step": "narrow inspector", "width_px": inspector.width, "field_size_px": [field.width, field.height], "focus": PICK}));
    checkpoint(&mut editor, output, checks, "01-keyboard-focus")?;

    tap(&mut editor, KeyCode::Enter);
    let tree = editor.tree();
    assert!(is_open(&editor.state));
    assert_eq!(editor.state.hovered, NONE);
    assert!(rect(&tree, NONE).y < rect(&tree, INTERPOLATE).y);
    assert!(node(&tree, NONE).children.iter().any(|&child| tree.get(child).is_some_and(|node| matches!(node.kind, WidgetKind::Icon { glyph: me_ui::icons::lucide::CHECK, .. }))), "popup marks the saved mode");
    tap(&mut editor, KeyCode::ArrowDown);
    assert_eq!(editor.state.hovered, INTERPOLATE);
    expect(&mut editor, Mode::None, [0, 0], false, true);
    let tree = editor.tree();
    assert_eq!(node(&tree, INTERPOLATE).style.fill_color, pk::PINK, "keyboard highlight is drawn on the pending option");
    for (id, text) in [(NONE, "None"), (INTERPOLATE, "Interpolate")] {
        let option = rect(&tree, id);
        assert!(option.x >= 0.0 && option.y >= 0.0 && option.x + option.width <= WINDOW[0] as f32 && option.y + option.height <= WINDOW[1] as f32);
        assert!(option.width > crate::kit::measure(text, 12.0, FontKind::Sans) + 40.0);
    }
    checkpoint(&mut editor, output, checks, "02-keyboard-popup")?;
    tap(&mut editor, KeyCode::Escape);
    assert!(!is_open(&editor.state));
    assert_eq!(editor.state.physics_ui.keyboard_target.as_deref(), Some(PICK));
    expect(&mut editor, Mode::None, [0, 0], false, true);

    choose(&mut editor, Mode::None);
    expect(&mut editor, Mode::None, [0, 0], false, true);
    choose(&mut editor, Mode::Interpolate);
    expect(&mut editor, Mode::Interpolate, [1, 0], true, true);
    key(&mut editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    expect(&mut editor, Mode::None, [0, 1], false, true);
    choose(&mut editor, Mode::None);
    expect(&mut editor, Mode::None, [0, 1], false, true);
    key(&mut editor, KeyCode::KeyY, ModifiersState::CONTROL);
    expect(&mut editor, Mode::Interpolate, [1, 0], true, true);
    assert_eq!(pose(&mut editor), initial_pose);
    checks.push(json!({"step": "keyboard edit, Esc, same value, Undo/Redo", "undo": 1, "redo": 0, "dirty": true, "selection": ACTOR_ID}));

    let actor = editor.entity(ACTOR);
    let authored = *editor.app.world.get::<RigidBody2D>(actor).unwrap();
    click(&mut editor, "P2BodyKind");
    click(&mut editor, "P2KindFixed");
    assert_eq!(body(&mut editor).kind, BodyKind::Fixed);
    read_only(&mut editor, Mode::Interpolate, [2, 0], true);
    let hint = label(&editor.tree(), "P2InterpolationHint::0");
    assert!(hint.starts_with("Applies only to"));
    checkpoint(&mut editor, output, checks, "03-fixed-locked")?;
    click(&mut editor, "P2BodyKind");
    click(&mut editor, "P2KindDynamic");
    expect(&mut editor, Mode::Interpolate, [3, 0], true, true);
    assert_eq!(body(&mut editor), authored);
    key(&mut editor, KeyCode::KeyS, ModifiersState::CONTROL);
    expect(&mut editor, Mode::Interpolate, [3, 0], false, true);
    let saved = load_scene_ron(&scene).map_err(|err| err.to_string())?;
    let record = saved.entities.iter().find(|record| record.stable_id == ACTOR_ID).unwrap();
    assert_eq!(record.rigid_body_2d, Some(authored));
    assert_eq!((record.translation, record.rotation, record.scale), (initial_pose.0.translation, initial_pose.0.rotation, initial_pose.0.scale));
    editor.state.open_scene_document(&scene, &mut editor.app)?;
    select(&mut editor, ACTOR);
    expect(&mut editor, Mode::Interpolate, [0, 0], false, true);
    assert_eq!(body(&mut editor), authored);
    assert_eq!(pose(&mut editor), initial_pose);
    checks.push(json!({"step": "save/reopen", "selection": ACTOR_ID, "mode": "Interpolate", "undo": 0, "redo": 0, "dirty": false}));

    verify_play(&mut editor, output, checks)
}

fn verify_play(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>) -> Result<(), String> {
    click(editor, PICK);
    tap(editor, KeyCode::Escape);
    choose(editor, Mode::None);
    choose(editor, Mode::Interpolate);
    key(editor, KeyCode::KeyZ, ModifiersState::CONTROL);
    expect(editor, Mode::None, [1, 1], true, true);
    let before = (body(editor), pose(editor), stacks(editor));
    editor.state.game_maximize_on_play = false;
    click(editor, "PlayButton");
    assert!(editor.state.is_playing && !editor.state.is_paused);
    let actor = editor.entity(ACTOR);
    editor.app.world.get_mut::<RigidBody2D>(actor).unwrap().interpolation = Mode::Interpolate;
    editor.state.scene_dirty = false;
    read_only(editor, Mode::Interpolate, [0, 0], false);
    checkpoint(editor, output, checks, "04-play-locked")?;
    click(editor, "PauseButton");
    assert!(editor.state.is_playing && editor.state.is_paused);
    read_only(editor, Mode::Interpolate, [0, 0], false);
    checkpoint(editor, output, checks, "05-pause-locked")?;
    let frame = editor.app.world.resource::<Time>().frame_count;
    click(editor, "StepButton");
    let time = editor.app.world.resource::<Time>();
    assert!(editor.state.is_playing && editor.state.is_paused);
    assert_eq!((time.frame_count, time.fixed_steps_this_frame), (frame + 1, 1));
    let stepped = pose(editor).0;
    assert_ne!(stepped.translation, before.1.0.translation, "Step must move the live body");
    assert_ne!(stepped.rotation, before.1.0.rotation, "Step must rotate the live body");
    read_only(editor, Mode::Interpolate, [0, 0], false);
    checkpoint(editor, output, checks, "06-step-locked")?;
    select(editor, COLLIDER);
    click(editor, "PlayButton");
    assert!(!editor.state.is_playing && !editor.state.is_paused);
    expect(editor, Mode::None, [1, 1], true, true);
    assert_eq!((body(editor), pose(editor), stacks(editor)), before);
    checkpoint(editor, output, checks, "07-stop-restored")?;
    key(editor, KeyCode::KeyY, ModifiersState::CONTROL);
    expect(editor, Mode::Interpolate, [2, 0], true, true);
    assert_eq!(pose(editor), before.1);
    Ok(())
}

fn tap(editor: &mut Verification, key_code: KeyCode) { key(editor, key_code, ModifiersState::empty()); editor.tree(); }

fn choose(editor: &mut Verification, mode: Mode) {
    tap(editor, KeyCode::Enter);
    assert!(is_open(&editor.state), "Enter opens Interpolation from its Inspector focus");
    let option = if mode == Mode::None { NONE } else { INTERPOLATE };
    if editor.state.hovered != option { tap(editor, KeyCode::ArrowDown); }
    assert_eq!(editor.state.hovered, option);
    tap(editor, KeyCode::Enter);
    assert!(!is_open(&editor.state));
}

fn read_only(editor: &mut Verification, mode: Mode, history: [usize; 2], dirty: bool) {
    expect(editor, mode, history, dirty, false);
    let tree = reveal(editor, READ_ONLY);
    let field = rect(&tree, READ_ONLY);
    let point = [field.x + field.width * 0.5, field.y + field.height * 0.5];
    assert!(rect(&tree, "InspectorBody").contains(point[0], point[1]));
    editor.click_position(point);
    key(editor, KeyCode::Digit3, ModifiersState::CONTROL);
    assert_eq!(editor.state.focus_panel, crate::state::FocusPanel::Inspector);
    for k in [KeyCode::Enter, KeyCode::ArrowDown, KeyCode::Enter] {
        tap(editor, k);
        assert_ne!(editor.state.physics_ui.keyboard_target.as_deref(), Some(PICK));
        assert!(!is_open(&editor.state));
    }
    tap(editor, KeyCode::Tab);
    assert!(editor.state.physics_ui.keyboard_target.as_deref().is_some_and(|target| target != PICK), "Tab skips the locked Interpolation field");
    expect(editor, mode, history, dirty, false);
}

fn body(editor: &mut Verification) -> RigidBody2D {
    let actor = editor.entity(ACTOR);
    *editor.app.world.get::<RigidBody2D>(actor).unwrap()
}

fn pose(editor: &mut Verification) -> (LocalTransform, WorldTransform) {
    let actor = editor.entity(ACTOR);
    (*editor.app.world.get::<LocalTransform>(actor).unwrap(), *editor.app.world.get::<WorldTransform>(actor).unwrap())
}

fn stacks(editor: &Verification) -> (Vec<(u64, String)>, Vec<(u64, String)>) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_labels(), log.redo_labels())
}

fn expect(editor: &mut Verification, mode: Mode, history: [usize; 2], dirty: bool, editable: bool) {
    let selected = editor.state.selected.and_then(|entity: Entity| scene_record_id(&editor.app.world, entity));
    assert_eq!(selected, Some(ACTOR_ID));
    assert_eq!(body(editor).interpolation, mode);
    let (undo, redo) = stacks(editor);
    assert_eq!([undo.len(), redo.len()], history);
    assert_eq!(editor.state.scene_dirty, dirty);
    let tree = editor.tree();
    let expected = if mode == Mode::None { "None" } else { "Interpolate" };
    let text = if editable { "P2Interpolation::lbl" } else { "P2Interpolation::value" };
    assert_eq!(label(&tree, text), expected);
    assert_eq!(find_named_rect(&tree, "P2Interpolation::chev").is_some(), editable);
    if !editable {
        let field = node(&tree, READ_ONLY);
        assert!(matches!(field.kind, WidgetKind::Panel) && field.style.hit_test_transparent);
    }
}

fn rect(tree: &UiTree, id: &str) -> UiRect { node(tree, id).computed_rect }

fn checkpoint(editor: &mut Verification, output: &Path, checks: &mut Vec<Value>, step: &str) -> Result<(), String> {
    let png = format!("ri-08-{step}.png");
    let pixels = editor.capture(&output.join(&png)).map_err(|err| err.to_string())?;
    let (undo, redo) = stacks(editor);
    let (local, world) = pose(editor);
    checks.push(json!({"step": step, "png": png, "rgba_blake3": blake3::hash(pixels.as_raw()).to_hex().as_str(),
        "mode": format!("{:?}", body(editor).interpolation), "selection": editor.state.selected.and_then(|entity| scene_record_id(&editor.app.world, entity)),
        "local_translation": local.translation, "local_rotation": local.rotation, "world_transform": world.matrix,
        "dirty": editor.state.scene_dirty, "undo": undo, "redo": redo, "playing": editor.state.is_playing, "paused": editor.state.is_paused}));
    Ok(())
}
