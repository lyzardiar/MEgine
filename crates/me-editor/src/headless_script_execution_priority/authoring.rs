use super::{BIN_SCENE, Editor, H, Host, RON_SCENE, Report, dispatch, expect};
use crate::{inspector_panel::{script, script_actions as actions, script_input as input}, state::FocusedInput, theme_ext::pk};
use me_ecs::Entity;
use me_scene::TransactionLog;
use me_ui::{FlexDir, UiStyle, UiTree, WidgetKind};
use serde_json::json;
use std::{fs, path::Path};
use winit::keyboard::KeyCode;

const FIELD: &str = "ScriptExecutionPriority_41";

pub(super) fn verify(report: &mut Report, mut editor: Editor, output: &Path, capture: bool) {
    let start = editor.state.selected.unwrap();
    let original = editor.app.world.get::<me_script::ScriptComponents>(start).unwrap().clone();
    let clean = !editor.state.scene_dirty;
    assert!(clean);

    let gpu = capture.then(|| me_gpu::GpuDevice::new_headless(me_gpu::GpuDeviceConfig::default()).expect("offscreen Inspector device"));
    let base_depth = depths(&editor);
    submit(&mut editor, start, "10");
    assert_eq!(depths(&editor), base_depth);
    assert!(!editor.state.scene_dirty);
    submit(&mut editor, start, "-2147483648");
    assert_eq!(depths(&editor), (base_depth.0 + 1, 0));
    assert!(editor.state.scene_dirty);
    assert_eq!(priority(&editor, start), i32::MIN);

    begin(&mut editor, start);
    let focus = tree(&editor, start);
    let value = focus.iter().find(|(_, node)| node.name == FIELD).unwrap().1;
    let label = crate::workspace::find_rect(&focus, "ScriptPriority_41::lbl").unwrap();
    let bounds = value.computed_rect;
    assert!(label.y + label.height <= bounds.y && bounds.width >= 104.0 && bounds.x + bounds.width <= 200.0);
    assert!(matches!(&value.kind, WidgetKind::TextInput { value, focused: true, .. } if value == "-2147483648"));
    assert_eq!(value.style.border_color, pk::PINK);
    if let Some(gpu) = &gpu { capture_tree(gpu, &focus, &editor, &output.join("inspector-200-edit.png")); }
    assert!(input::cancel(&mut editor.state, &mut editor.app));

    for rejected in ["", "1.5", "1e3", "2147483648", "-2147483649"] {
        submit(&mut editor, start, rejected);
        assert_eq!(depths(&editor), (base_depth.0 + 1, 0));
        assert_eq!(priority(&editor, start), i32::MIN);
        assert_eq!(editor.state.script_ui.priority_error, Some((start, 41)));
    }
    let invalid = tree(&editor, start);
    assert!(crate::workspace::find_rect(&invalid, "ScriptPriorityError_41::0").is_some());
    if let Some(gpu) = &gpu { capture_tree(gpu, &invalid, &editor, &output.join("inspector-200-error.png")); }
    begin(&mut editor, start);
    actions::input_text(&mut editor.state, "2147483647");
    assert!(input::cancel(&mut editor.state, &mut editor.app));
    assert_eq!(priority(&editor, start), i32::MIN);
    assert_eq!(depths(&editor), (base_depth.0 + 1, 0));
    submit(&mut editor, start, "2147483647");
    assert_eq!(priority(&editor, start), i32::MAX);
    submit(&mut editor, start, "-30");
    assert_eq!(depths(&editor), (base_depth.0 + 3, 0));

    for expected in [i32::MAX, i32::MIN, 10] {
        editor.state.undo(&mut editor.app).unwrap();
        assert_eq!(priority(&editor, start), expected);
    }
    run_authored(report, &mut editor, "SP-04-undo", "CBDA");
    for expected in [i32::MIN, i32::MAX, -30] {
        editor.state.redo(&mut editor.app).unwrap();
        let selected = editor.state.selected.unwrap();
        assert_eq!(priority(&editor, selected), expected);
    }
    let depth = depths(&editor);
    let selected = editor.state.selected.unwrap();
    let mut authored = original;
    authored.slots[0].execution_priority = -30;
    assert_eq!(editor.app.world.get::<me_script::ScriptComponents>(selected), Some(&authored));
    run_authored(report, &mut editor, "SP-04-redo", "ACBD");
    let selected = editor.state.selected.unwrap();
    assert_eq!(depths(&editor), depth);
    assert!(editor.state.scene_dirty);
    assert_eq!(me_scene::scene_record_id(&editor.app.world, selected), Some(501));
    assert_eq!(editor.app.world.get::<me_script::ScriptComponents>(selected), Some(&authored));

    let events = report.start(&mut editor, "SP-04-lock", 1);
    assert_eq!(events.len(), 8);
    let selected = editor.state.selected.unwrap();
    let read_only = tree(&editor, selected);
    assert!(!editor.state.script_ui.focus_order.borrow().iter().any(|id| id == FIELD));
    if let Some(gpu) = &gpu { capture_tree(gpu, &read_only, &editor, &output.join("inspector-200-play.png")); }
    actions::begin_execution_priority(&mut editor.state, &editor.app, selected, 41);
    assert!(editor.state.script_ui.draft.is_none());
    editor.state.toggle_pause();
    actions::begin_execution_priority(&mut editor.state, &editor.app, selected, 41);
    assert!(editor.state.script_ui.draft.is_none());
    assert_eq!(depths(&editor), (0, 0));
    assert_eq!(priority(&editor, selected), -30);
    editor.stop();
    report.record(&mut editor, "SP-04-lock", "stop", 1);
    assert_eq!(depths(&editor), depth);

    editor.state.save_current_scene(&mut editor.app);
    assert!(!editor.state.scene_dirty);
    editor.state.open_scene_document(Path::new(RON_SCENE), &mut editor.app).unwrap();
    editor.state.select_by_name(&mut editor.app, "P");
    let selected = editor.state.selected.unwrap();
    assert_eq!(editor.app.world.get::<me_script::ScriptComponents>(selected), Some(&authored));
    let saved = editor.project.join(RON_SCENE);
    let loaded = me_scene::load_scene_ron(&saved).unwrap();
    me_scene::save_scene_bin(&editor.project.join(BIN_SCENE), &loaded).unwrap();
    run_authored(report, &mut editor, "SP-04-reopen", "ACBD");
    report.write(json!({"type": "inspector", "undo_depth": depth.0, "redo_depth": depth.1, "play_undo_depth": 0, "priority": -30,
        "slot_id": 41, "entity_stable_id": 501, "label_above_input": true, "input_width": bounds.width, "locked_in_play_and_pause": true,
        "scene_blake3": blake3::hash(&fs::read(saved).unwrap()).to_hex().as_str(),
        "binary_blake3": blake3::hash(&fs::read(editor.project.join(BIN_SCENE)).unwrap()).to_hex().as_str()}));
}

fn depths(editor: &Editor) -> (usize, usize) {
    let log = editor.app.world.resource::<TransactionLog>();
    (log.undo_len(), log.redo_len())
}

fn priority(editor: &Editor, entity: Entity) -> i32 { actions::slot(&editor.app, entity, 41).unwrap().execution_priority }

fn tree(editor: &Editor, entity: Entity) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(200.0),
        height: Some(500.0), fill_color: pk::INPUT, ..Default::default() });
    tree.set_root(root);
    editor.state.script_ui.focus_order.borrow_mut().clear();
    script::build(&mut tree, &editor.app, &editor.state, root, entity, 200.0);
    tree.compute_layout(200.0, 500.0);
    tree
}

fn begin(editor: &mut Editor, entity: Entity) {
    tree(editor, entity);
    assert!(input::press(&mut editor.state, &mut editor.app, FIELD, [0.0; 2], false));
    assert_eq!(editor.state.focused_input, FocusedInput::InspectorScript);
}

fn submit(editor: &mut Editor, entity: Entity, text: &str) {
    begin(editor, entity);
    actions::input_text(&mut editor.state, text);
    assert!(input::key(&mut editor.state, &mut editor.app, KeyCode::Enter, false, false, false));
}

fn run_authored(report: &mut Report, editor: &mut Editor, session: &str, order: &str) {
    let events = report.start(editor, session, 1);
    expect(&events, "Awake:A Enable:A Awake:B Enable:B Awake:C Enable:C Awake:D Enable:D", 1);
    editor.frame(0.0);
    assert_eq!(report.record(editor, session, "start", 1).len(), 9);
    editor.frame(H);
    expect(&report.record(editor, session, "fixed-and-update", 1), &dispatch(order, 1), 1);
    editor.stop();
    report.record(editor, session, "stop", 1);
}

fn capture_tree(gpu: &std::sync::Arc<me_gpu::GpuDevice>, tree: &UiTree, editor: &Editor, file: &Path) {
    let [width, height] = [200, 500];
    let target = me_gpu::OffscreenCaptureTarget::new(gpu, width, height);
    let mut compositor = crate::compositor::EditorCompositor::new(gpu.clone(), target.format);
    let paint = compositor.collect_ui_paint(tree);
    compositor.render_frame(&[], crate::overlay_cfg(&editor.app, &editor.state), false, &paint, &target.view, [width, height]);
    let rgba = target.readback_rgba8(gpu).unwrap();
    image::save_buffer(file, &rgba, width, height, image::ColorType::Rgba8).unwrap();
}
