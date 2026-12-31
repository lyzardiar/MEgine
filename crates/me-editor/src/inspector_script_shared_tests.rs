use super::{Fixture, actions};
use super::super::script_input;
use crate::{selection::Selection, state::EditorState, workspace::layout_published_workspace};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, TransactionLog};
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue as Value, ScriptSlot};
use me_ui::{UiTree, WidgetKind};
use winit::keyboard::KeyCode;

const SCRIPT: &str = "assets/Shared.mjs";
const OTHER: &str = "assets/Other.mjs";

fn setup() -> (Fixture, App, EditorState, [Entity; 3]) {
    let fixture = Fixture::new();
    let source = r#"export default {fields: {
        speed: {type: 'f32', default: 2, inspector: {min: 1, max: 4}},
        active: {type: 'bool'},
        local: {type: 'vec2'},
        serial: {type: 'i32', inspector: {readOnly: true}},
        drift: {type: 'i32'},
        target: {type: 'entity'},
        image: {type: 'asset'},
        weights: {type: 'i32[]'},
        unequal: {type: 'i32[]'}
    }};"#;
    for path in [SCRIPT, OTHER] { std::fs::write(fixture.0.join(path), source).unwrap(); }
    std::fs::write(fixture.0.join("assets/picker-fixture.txt"), b"asset picker fixture").unwrap();
    let mut app = crate::build_editor_app(true);
    let entities = [(3, 1.0, true), (9, 3.0, false), (11, 2.0, false)].map(|(slot_id, speed, active)| {
        let fields = [
            ("speed", Value::F32(speed)), ("active", Value::Bool(active)), ("local", Value::Vec2([speed, slot_id as f32])),
            ("weights", Value::I32List(vec![slot_id as i32, 7])),
            ("unequal", Value::I32List(vec![7; if slot_id == 3 { 1 } else { 2 }])),
        ]
            .into_iter().chain((slot_id == 3).then_some(("drift", Value::Str("old type".into()))))
            .map(|(name, value)| ScriptFieldEntry { name: name.into(), value }).collect();
        let mut slots = vec![ScriptSlot { slot_id, script_path: SCRIPT.into(), fields, ..Default::default() }];
        if slot_id == 3 { slots.push(ScriptSlot { slot_id: 2, script_path: OTHER.into(), ..Default::default() }); }
        app.world.spawn((LocalTransform::IDENTITY, SceneName(format!("Object {slot_id}")), ScriptComponents::from_slots(slots, slot_id + 1))).id()
    });
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    state.asset_index.push(crate::state::DiskAssetEntry { path: state.assets_root.join("picker-fixture.txt"), name: "picker-fixture.txt".into(), is_dir: false, ext: "txt".into() });
    state.select_entities(Selection::group(entities[..2].to_vec()), &app);
    (fixture, app, state, entities)
}

fn saved(app: &App, entity: Entity, slot: u32, name: &str) -> Option<Value> { actions::saved(actions::slot(app, entity, slot).unwrap(), name).cloned() }
fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }
fn layout(app: &mut App, state: &EditorState) -> UiTree { layout_published_workspace(app, state, 1600.0, 1080.0) }
fn field_id(tree: &UiTree, axis: &str, name: &str) -> String {
    let prefix = format!("ScriptShared_3_{axis}_{name}_");
    tree.iter().find(|(_, node)| node.name.starts_with(&prefix) && !node.name.contains("::")).unwrap().1.name.clone()
}
fn press(state: &mut EditorState, app: &mut App, id: &str) { assert!(script_input::press(state, app, id, [0.0; 2], false)); }
fn enter(state: &mut EditorState, app: &mut App) { assert!(script_input::key(state, app, KeyCode::Enter, false, false, false)); }

#[test]
fn shared_script_fields_author_one_history_step_and_preserve_other_slots() {
    let (_fixture, mut app, mut state, [a, b, other]) = setup();
    let tree = layout(&mut app, &state);
    let speed = field_id(&tree, "value", "speed");
    let active = field_id(&tree, "value", "active");
    let local_x = field_id(&tree, "X", "local");
    assert!(tree.iter().any(|(_, node)| node.name == speed && matches!(&node.kind, WidgetKind::TextInput { value, .. } if value == "Mixed")));
    assert!(tree.iter().any(|(_, node)| node.name == format!("{active}::mixed")));
    let warning = tree.iter().filter_map(|(_, node)| match &node.kind {
        WidgetKind::Label { text, .. } if node.name.starts_with("SharedScriptUnmatched::") => Some(text.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ");
    assert_eq!(warning, "Only matching script slots and fields are shown.");
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with("ScriptShared_3_value_drift_") || node.name.starts_with("ScriptShared_2_value_speed_")));
    let other_slot = actions::slot(&app, a, 2).unwrap().clone();
    let before_other = app.world.get::<ScriptComponents>(other).unwrap().clone();
    press(&mut state, &mut app, &speed);
    actions::input_text(&mut state, "2.5");
    enter(&mut state, &mut app);
    assert_eq!(history(&app), 1);
    assert_eq!(saved(&app, a, 3, "speed"), Some(Value::F32(2.5)));
    assert_eq!(saved(&app, b, 9, "speed"), Some(Value::F32(2.5)));
    assert_eq!(actions::slot(&app, a, 2), Some(&other_slot));
    assert_eq!(app.world.get::<ScriptComponents>(other), Some(&before_other));
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_shared_script_field"));
    assert_eq!(saved(&app, a, 3, "speed"), Some(Value::F32(1.0)));
    assert_eq!(saved(&app, b, 9, "speed"), Some(Value::F32(3.0)));
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_shared_script_field"));
    assert_eq!(saved(&app, b, 9, "speed"), Some(Value::F32(2.5)));
    press(&mut state, &mut app, &active);
    assert_eq!(saved(&app, a, 3, "active"), Some(Value::Bool(true)));
    assert_eq!(saved(&app, b, 9, "active"), Some(Value::Bool(true)));
    press(&mut state, &mut app, &local_x);
    actions::input_text(&mut state, "7");
    enter(&mut state, &mut app);
    assert_eq!(saved(&app, a, 3, "local"), Some(Value::Vec2([7.0, 3.0])));
    assert_eq!(saved(&app, b, 9, "local"), Some(Value::Vec2([7.0, 9.0])));
    assert_eq!(history(&app), 3);
}

#[test]
fn shared_script_fields_reject_invalid_cancelled_locked_and_stale_edits() {
    let (_fixture, mut app, mut state, [a, b, c]) = setup();
    let tree = layout(&mut app, &state);
    let speed = field_id(&tree, "value", "speed");
    let serial = field_id(&tree, "value", "serial");
    press(&mut state, &mut app, &serial);
    assert!(state.script_ui.draft.is_none());
    for text in ["NaN", "5"] {
        press(&mut state, &mut app, &speed);
        actions::input_text(&mut state, text);
        enter(&mut state, &mut app);
        assert_eq!(history(&app), 0);
    }
    assert!(state.status_message.contains("Range: 1 to 4"));
    press(&mut state, &mut app, &speed);
    actions::input_text(&mut state, "2.5");
    assert!(script_input::cancel(&mut state, &mut app));
    press(&mut state, &mut app, &speed);
    actions::input_text(&mut state, "2.5");
    state.locked_entities.insert(b.to_bits());
    enter(&mut state, &mut app);
    assert!(state.locked_entities.remove(&b.to_bits()));
    press(&mut state, &mut app, &speed);
    actions::input_text(&mut state, "2.5");
    state.select_entities(Selection::group(vec![a, c]), &app);
    actions::finish_draft(&mut state, &mut app, true);
    press(&mut state, &mut app, &speed);
    assert!(state.script_ui.draft.is_none());
    assert_eq!(history(&app), 0);
    assert_eq!(saved(&app, a, 3, "speed"), Some(Value::F32(1.0)));
    assert_eq!(saved(&app, b, 9, "speed"), Some(Value::F32(3.0)));
    assert_eq!(saved(&app, c, 11, "speed"), Some(Value::F32(2.0)));
}

#[test]
fn shared_script_fields_assign_references_in_one_step_and_cancel_stale_pickers() {
    let (_fixture, mut app, mut state, [a, b, c]) = setup();
    let tree = layout(&mut app, &state);
    let target = field_id(&tree, "value", "target");
    let image = field_id(&tree, "value", "image");
    let choice = format!("ScriptPick_Entity_{}@{target}", c.to_bits());
    press(&mut state, &mut app, &target);
    assert!(state.script_ui.popup.is_some());
    assert!(script_input::cancel(&mut state, &mut app));
    assert_eq!(history(&app), 0);
    press(&mut state, &mut app, &target);
    press(&mut state, &mut app, &choice);
    assert_eq!(history(&app), 1);
    for (entity, slot) in [(a, 3), (b, 9)] {
        let Some(Value::EntityRef(reference)) = saved(&app, entity, slot, "target") else { panic!("missing authored reference"); };
        assert_eq!(actions::entity_ref(&app, reference), Some(c));
    }
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_shared_script_field"));
    assert_eq!(saved(&app, a, 3, "target"), None);
    assert_eq!(saved(&app, b, 9, "target"), None);
    press(&mut state, &mut app, &image);
    state.asset_index.insert(0, crate::state::DiskAssetEntry { path: state.project_root.join(SCRIPT), name: "Shared.mjs".into(), is_dir: false, ext: "mjs".into() });
    press(&mut state, &mut app, &format!("ScriptPick_Asset_assets/picker-fixture.txt@{image}"));
    assert_eq!(history(&app), 1);
    assert_eq!(saved(&app, a, 3, "image"), Some(Value::AssetRef { guid: None, path: "assets/picker-fixture.txt".into() }));
    assert_eq!(saved(&app, b, 9, "image"), saved(&app, a, 3, "image"));
    press(&mut state, &mut app, &target);
    state.select_entities(Selection::group(vec![a, c]), &app);
    script_input::press(&mut state, &mut app, &choice, [0.0; 2], false);
    assert_eq!(history(&app), 1);
    assert_eq!(saved(&app, a, 3, "target"), None);
    assert_eq!(saved(&app, c, 11, "target"), None);
}

#[test]
fn shared_script_fields_edit_equal_length_lists_and_reject_stale_indices() {
    let (_fixture, mut app, mut state, [a, b, _]) = setup();
    let tree = layout(&mut app, &state);
    let item = field_id(&tree, "value", "weights_item0");
    let unequal = field_id(&tree, "value", "unequal");
    assert!(tree.iter().any(|(_, node)| node.name == unequal && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Mixed lengths · Read-only")));
    press(&mut state, &mut app, &unequal);
    assert!(state.script_ui.draft.is_none());
    press(&mut state, &mut app, &item);
    actions::input_text(&mut state, "21");
    enter(&mut state, &mut app);
    assert_eq!(history(&app), 1);
    assert_eq!(saved(&app, a, 3, "weights"), Some(Value::I32List(vec![21, 7])));
    assert_eq!(saved(&app, b, 9, "weights"), Some(Value::I32List(vec![21, 7])));
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_shared_script_field"));
    assert_eq!(saved(&app, a, 3, "weights"), Some(Value::I32List(vec![3, 7])));
    assert_eq!(saved(&app, b, 9, "weights"), Some(Value::I32List(vec![9, 7])));
    let item = field_id(&layout(&mut app, &state), "value", "weights_item0");
    press(&mut state, &mut app, &item);
    actions::input_text(&mut state, "15");
    let mut scripts = app.world.get_mut::<ScriptComponents>(b).unwrap();
    scripts.slots[0].fields.iter_mut().find(|field| field.name == "weights").unwrap().value = Value::I32List(vec![7, 9]);
    enter(&mut state, &mut app);
    assert_eq!(history(&app), 0);
    assert_eq!(saved(&app, a, 3, "weights"), Some(Value::I32List(vec![3, 7])));
    assert_eq!(saved(&app, b, 9, "weights"), Some(Value::I32List(vec![7, 9])));
}
