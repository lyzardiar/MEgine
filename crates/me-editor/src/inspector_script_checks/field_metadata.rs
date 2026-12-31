//! Script field metadata regressions.

use super::*;

#[test]
fn declared_inspector_renders_metadata_and_keeps_saved_keys() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    std::fs::write(fixture.0.join("assets/Behaviour.mjs"), r#"export default { fields: {
        speed: {type: 'f32', default: 2, inspector: {label: 'Walk Speed', group: 'Motion', tooltip: 'Meters per second.', min: 1.5, max: 3}},
        count: {type: 'i32'},
        offset: {type: 'vec3', inspector: {group: 'Motion'}}
    } };"#).unwrap();
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(420.0), height: Some(800.0), ..Default::default() });
    tree.set_root(root);
    script::build(&mut tree, &app, &state, root, entity, 420.0);
    tree.compute_layout(420.0, 800.0);
    let label = |name: &str| tree.iter().find_map(|(_, node)| {
        if node.name == name && let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
    }).unwrap();
    assert_eq!(label("ScriptProperty_1_speed::lbl"), "Walk Speed");
    assert_eq!(label("ScriptFieldGroupTitle_1_speed::0"), "Motion");
    assert_eq!(label("ScriptFieldHelp_1_speed::0"), "Meters per second.");
    assert_eq!(label("ScriptFieldRange_1_speed::0"), "Range: 1.5 to 3");
    assert!(rect(&tree, "ScriptField_1_offset_X").y < rect(&tree, "ScriptField_1_count").y);
    assert!(state.script_ui.focus_order.borrow().iter().any(|id| id == "ScriptField_1_speed"));
    let saved = |app: &App| actions::saved(actions::slot(app, entity, 1).unwrap(), "speed").cloned();
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptField_1_speed"));
    actions::input_text(&mut state, "4");
    actions::commit_draft(&mut state, &mut app);
    assert_eq!(saved(&app), Some(ScriptFieldValue::F32(1.0)));
    assert!(state.status_message.contains("Range: 1.5 to 3"));
    assert!(state.undo(&mut app).is_none());
    assert!(actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 0.0));
    assert!(actions::move_scrub(&mut state, &mut app, 75.0));
    assert!(actions::move_scrub(&mut state, &mut app, 200.0));
    assert!(actions::finish_scrub(&mut state, &mut app));
    assert_eq!(saved(&app), Some(ScriptFieldValue::F32(2.5)));
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app), Some(ScriptFieldValue::F32(1.0)));
}

#[test]
fn declared_inspector_read_only_survives_edit_reset_and_paste() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    std::fs::write(fixture.0.join("assets/Behaviour.mjs"), r#"export default { fields: {
        speed: {type: 'f32', inspector: {readOnly: true}},
        active: {type: 'bool', inspector: {readOnly: true}},
        count: {type: 'i32', inspector: {min: 0, max: 8}}
    } };"#).unwrap();
    let saved = |app: &App, name| actions::saved(actions::slot(app, entity, 1).unwrap(), name).cloned();
    assert!(!actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 0.0));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptField_1_speed"));
    assert!(state.script_ui.draft.is_none());
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptField_1_active"));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptFieldReset_1_speed"));
    assert_eq!(saved(&app, "speed"), Some(ScriptFieldValue::F32(1.0)));
    assert_eq!(saved(&app, "active"), None);
    assert!(state.undo(&mut app).is_none());

    state.script_ui.copied = Some(ScriptSlot { fields: vec![
        ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::F32(9.0) },
        ScriptFieldEntry { name: "count".into(), value: ScriptFieldValue::I32(9) },
    ], ..Default::default() });
    actions::slot_action(&mut state, &mut app, entity, 1, "PasteValues");
    assert_eq!(saved(&app, "count"), None);
    state.script_ui.copied.as_mut().unwrap().fields[1].value = ScriptFieldValue::I32(8);
    actions::slot_action(&mut state, &mut app, entity, 1, "PasteValues");
    assert_eq!(saved(&app, "speed"), Some(ScriptFieldValue::F32(1.0)));
    assert_eq!(saved(&app, "count"), Some(ScriptFieldValue::I32(8)));
    actions::slot_action(&mut state, &mut app, entity, 1, "Reset");
    assert_eq!(saved(&app, "speed"), Some(ScriptFieldValue::F32(1.0)));
    assert_eq!(saved(&app, "count"), None);
    assert_eq!(state.undo(&mut app).as_deref(), Some("reset_script_fields"));
    assert_eq!(saved(&app, "count"), Some(ScriptFieldValue::I32(8)));
}

#[test]
fn declared_inspector_rejects_invalid_metadata() {
    let fixture = Fixture::new();
    for (index, definition) in [
        "{type: 'i32', inspector: []}",
        "{type: 'i32', inspector: {label: 8}}",
        "{type: 'i32', inspector: {readOnly: 'yes'}}",
        "{type: 'i32', inspector: {min: 0.5}}",
        "{type: 'i32', inspector: {max: Infinity}}",
        "{type: 'f32', inspector: {min: 1, max: 0}}",
        "{type: 'f32', default: 3, inspector: {max: 2}}",
        "{type: 'vec3', inspector: {max: 1}}",
    ].into_iter().enumerate() {
        let path = format!("assets/InvalidInspector{index}.mjs");
        std::fs::write(fixture.0.join(&path), format!("export default {{ fields: {{ amount: {definition} }} }};")).unwrap();
        assert!(me_script::query_script_schema(&fixture.0, None, &path).is_err(), "{definition}");
    }
    let path = "assets/ValidInspector.mjs";
    std::fs::write(fixture.0.join(path), "export default { fields: { amount: {type: 'f32', default: 0.1, inspector: {min: 0.1, max: 0.1}}, legacy: {type: 'i32'} } };").unwrap();
    let schema = me_script::query_script_schema(&fixture.0, None, path).unwrap();
    assert!(schema.fields[0].inspector.accepts(&ScriptFieldValue::F32(0.1)));
    assert_eq!(schema.fields[1].inspector_label(), "legacy");
    assert_eq!(schema.fields[1].inspector, Default::default());
}
