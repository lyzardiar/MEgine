//! Regressions for Inspector PropertyDrawers and multi-level nested group folding.

use super::*;
use crate::workspace::find_rect;
use me_script::ScriptFieldEntry;
use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

struct DrawerFixture(PathBuf);

impl DrawerFixture {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../tmp/docs-artifacts/script-drawers-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        Self(root.canonicalize().unwrap())
    }
}

impl Drop for DrawerFixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn setup(fixture: &DrawerFixture, app: &mut App, fields: Vec<ScriptFieldEntry>) -> (EditorState, Entity) {
    let script_path = fixture.0.join("assets/DrawerSample.mjs");
    std::fs::write(&script_path, r#"export default { fields: {
        stats: { type: 'i32', default: 3, inspector: { group: 'Stats' } },
        mode: { type: 'string', default: 'fast', inspector: { group: 'Combat', options: [{ label: 'Fast', value: 'fast' }, { label: 'Heavy', value: 'heavy' }] } },
        damage: { type: 'f32', default: 5, inspector: { group: 'Combat/Damage', header: 'Damage Setup', space: 12, slider: true, min: 0, max: 10, step: 2.5 } },
        tier: { type: 'i32', default: 0, inspector: { group: 'Combat/Damage', slider: true, min: 0, max: 5, step: 2 } },
        critChance: { type: 'f32', default: 0.25, inspector: { group: 'Combat/Damage/Crit', slider: true, min: 0, max: 1, step: 0.25 } },
        notes: { type: 'string', default: 'line1\nline2', inspector: { multiline: true } },
        locked: { type: 'f32', default: 5, inspector: { readOnly: true, slider: true, min: 0, max: 10, step: 1 } },
        lockedMode: { type: 'string', default: 'fast', inspector: { readOnly: true, options: [{ label: 'Fast', value: 'fast' }, { label: 'Heavy', value: 'heavy' }] } }
    } };"#).unwrap();
    let state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let entity = app.world.spawn((
        me_ecs::LocalTransform::IDENTITY,
        me_scene::SceneName("Drawer owner".into()),
        ScriptComponents::from_slots(vec![ScriptSlot {
            slot_id: 1,
            script_path: "assets/DrawerSample.mjs".into(),
            fields,
            ..Default::default()
        }], 2),
    )).id();
    (state, entity)
}

fn build_tree(app: &App, state: &EditorState, entity: Entity, width: f32) -> UiTree {
    state.script_ui.focus_order.borrow_mut().clear();
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(1200.0), ..Default::default() });
    tree.set_root(root);
    build(&mut tree, app, state, root, entity, width);
    tree.compute_layout(width, 1200.0);
    tree
}

fn label_text<'a>(tree: &'a UiTree, name: &str) -> Option<&'a str> {
    tree.iter().find_map(|(_, node)| {
        if node.name == name && let WidgetKind::Label { text, .. } = &node.kind { Some(text.as_str()) } else { None }
    })
}

fn has_node(tree: &UiTree, name: &str) -> bool {
    tree.iter().any(|(_, node)| node.name == name)
}

fn saved(app: &App, entity: Entity, name: &str) -> Option<Value> {
    actions::saved(actions::slot(app, entity, 1).unwrap(), name).cloned()
}

#[test]
fn drawers_render_all_expected_nodes() {
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (state, entity) = setup(&fixture, &mut app, vec![
        ScriptFieldEntry { name: "mode".into(), value: Value::Str("legacy".into()) },
    ]);
    let tree = build_tree(&app, &state, entity, 420.0);

    // Backward-compatible single-level group title.
    assert_eq!(label_text(&tree, "ScriptFieldGroupTitle_1_stats::0"), Some("Stats"));
    assert!(has_node(&tree, "ScriptGrpFold_1_Stats"));
    assert!(has_node(&tree, "ScriptFieldGroup_1_stats"));

    // Multi-level nested group fold headers (3 levels) and non-leaf path container IDs.
    for id in [
        "ScriptGrpFold_1_Combat",
        "ScriptGrpFold_1_Combat/Damage",
        "ScriptGrpFold_1_Combat/Damage/Crit",
        "ScriptFieldGroupPath_1_Combat",
        "ScriptFieldGroupPath_1_Combat/Damage",
        "ScriptFieldGroup_1_critChance",
    ] {
        assert!(has_node(&tree, id), "missing {id}");
    }

    // Decorators: Space height and bold Header text.
    let space = find_rect(&tree, "ScriptFieldSpace_1_damage").expect("missing spacer");
    assert!((space.height - 12.0).abs() < 0.01);
    assert_eq!(label_text(&tree, "ScriptFieldHeader_1_damage::lbl"), Some("Damage Setup"));

    // Slider track and step buttons.
    for id in [
        "ScriptSlider_1_damage",
        "ScriptSliderDec_1_damage",
        "ScriptSliderInc_1_damage",
        "ScriptField_1_damage",
    ] {
        assert!(has_node(&tree, id), "missing {id}");
    }

    // Dropdown trigger shows invalid warning for unknown saved value.
    assert_eq!(label_text(&tree, "ScriptOptBtn_1_mode::lbl"), Some("legacy (Invalid)"));

    // Multiline text area uses >= 56px height.
    let notes = find_rect(&tree, "ScriptField_1_notes").expect("missing multiline box");
    assert!(notes.height >= 56.0, "expected >= 56px, got {}", notes.height);
}

#[test]
fn nested_groups_fold_and_expand_cleanly() {
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());

    let tree = build_tree(&app, &state, entity, 420.0);
    assert!(has_node(&tree, "ScriptOptBtn_1_mode"));
    assert!(has_node(&tree, "ScriptField_1_damage"));
    assert!(has_node(&tree, "ScriptField_1_critChance"));

    // Fold level 2 group "Combat/Damage": level 1 stays open, children hide.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptGrpFold_1_Combat/Damage"));
    let tree = build_tree(&app, &state, entity, 420.0);
    assert!(has_node(&tree, "ScriptOptBtn_1_mode"));
    assert!(has_node(&tree, "ScriptGrpFold_1_Combat/Damage"));
    assert!(!has_node(&tree, "ScriptField_1_damage"));
    assert!(!has_node(&tree, "ScriptField_1_critChance"));
    assert!(!has_node(&tree, "ScriptGrpFold_1_Combat/Damage/Crit"));

    // Fold level 1 group "Combat": entire subtree hides.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptGrpFold_1_Combat"));
    let tree = build_tree(&app, &state, entity, 420.0);
    assert!(has_node(&tree, "ScriptGrpFold_1_Combat"));
    assert!(!has_node(&tree, "ScriptOptBtn_1_mode"));
    assert!(!has_node(&tree, "ScriptGrpFold_1_Combat/Damage"));

    // Expand both back.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptGrpFold_1_Combat"));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptGrpFold_1_Combat/Damage"));
    let tree = build_tree(&app, &state, entity, 420.0);
    assert!(has_node(&tree, "ScriptField_1_damage"));
    assert!(has_node(&tree, "ScriptField_1_critChance"));
}

#[test]
fn dropdown_expands_picks_option_with_undo_redo() {
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, vec![
        ScriptFieldEntry { name: "mode".into(), value: Value::Str("legacy".into()) },
    ]);

    // Dropdown closed initially.
    let tree = build_tree(&app, &state, entity, 420.0);
    assert!(!has_node(&tree, "ScriptOptPick_1_mode_0"));

    // Open dropdown.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptOptBtn_1_mode"));
    let tree = build_tree(&app, &state, entity, 420.0);
    assert_eq!(label_text(&tree, "ScriptOptPick_1_mode_0::lbl"), Some("Fast"));
    assert_eq!(label_text(&tree, "ScriptOptPick_1_mode_1::lbl"), Some("Heavy"));

    // Pick valid option "Heavy" -> commits transaction and closes dropdown.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptOptPick_1_mode_1"));
    assert_eq!(saved(&app, entity, "mode"), Some(Value::Str("heavy".into())));
    assert!(state.script_ui.open_dropdown.is_none());

    // Undo / Redo round-trip.
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, entity, "mode"), Some(Value::Str("legacy".into())));
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, entity, "mode"), Some(Value::Str("heavy".into())));
}

#[test]
fn slider_step_ratio_clamp_and_read_only_guard() {
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());

    // F32 slider with step 2.5 in [0, 10], default 5.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_damage"));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(7.5)));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_damage"));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));
    // Clamped at max.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_damage"));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));

    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(7.5)));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderDec_1_damage"));
    assert_eq!(saved(&app, entity, "damage"), None); // back to default 5.0

    // Position-ratio snap and clamp.
    let target = super::FieldTarget { entity, slot: 1, name: "damage".into(), axis: None, element: None };
    assert!(actions::set_slider_ratio(&mut state, &mut app, &target, 0.34));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(2.5)));
    assert!(actions::set_slider_ratio(&mut state, &mut app, &target, 1.5));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));

    // I32 slider with step 2 in [0, 5], default 0.
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_tier"));
    assert_eq!(saved(&app, entity, "tier"), Some(Value::I32(2)));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_tier"));
    assert_eq!(saved(&app, entity, "tier"), Some(Value::I32(4)));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_tier"));
    assert_eq!(saved(&app, entity, "tier"), Some(Value::I32(5)));

    // Read-only slider and dropdown reject writes.
    let locked_target = super::FieldTarget { entity, slot: 1, name: "locked".into(), axis: None, element: None };
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderInc_1_locked"));
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptSliderDec_1_locked"));
    assert!(!actions::set_slider_ratio(&mut state, &mut app, &locked_target, 0.9));
    assert_eq!(saved(&app, entity, "locked"), None);

    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptOptBtn_1_lockedMode"));
    assert!(state.script_ui.open_dropdown.is_none());
    assert!(actions::trigger_field(&mut state, &mut app, entity, "ScriptOptPick_1_lockedMode_1"));
    assert_eq!(saved(&app, entity, "lockedMode"), None);
}

#[test]
fn slider_track_press_drag_commits_single_undo_and_esc_cancels() {
    use crate::inspector_panel::script_input;
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());
    state.selected = Some(entity);
    let tree = build_tree(&app, &state, entity, 420.0);
    let rect = find_rect(&tree, "ScriptSlider_1_damage").expect("missing slider track");
    assert!(rect.width > 0.0);

    let initial_undo = app.world.resource::<me_scene::TransactionLog>().undo_len();
    let x_at = |ratio: f32| rect.x + rect.width * ratio;

    // Press at 0.25 -> live preview updates to 2.5 without committing undo yet.
    assert!(script_input::press_with_rect(&mut state, &mut app, "ScriptSlider_1_damage", Some(rect), [x_at(0.25), rect.y + rect.height * 0.5], false));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(2.5)));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), initial_undo);

    // Drag across multiple points -> live preview follows cursor, still zero undo records.
    assert!(actions::move_scrub(&mut state, &mut app, x_at(0.5)));
    assert_eq!(saved(&app, entity, "damage"), None); // back at default 5.0
    assert!(actions::move_scrub(&mut state, &mut app, x_at(1.0)));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), initial_undo);

    // Release commits exactly 1 undo transaction.
    assert!(actions::finish_scrub(&mut state, &mut app));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), initial_undo + 1);
    assert!(state.script_ui.draft.is_none());

    // Clicking at the current value and releasing must not open a text draft.
    assert!(script_input::press_with_rect(&mut state, &mut app, "ScriptSlider_1_damage", Some(rect), [x_at(1.0), rect.y + rect.height * 0.5], false));
    assert!(actions::finish_scrub(&mut state, &mut app));
    assert!(state.script_ui.draft.is_none());
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), initial_undo + 1);

    // Drag then Esc cancels and restores pre-drag value without creating an undo record.
    assert!(script_input::press_with_rect(&mut state, &mut app, "ScriptSlider_1_damage", Some(rect), [x_at(0.0), rect.y + rect.height * 0.5], false));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(0.0)));
    assert!(script_input::cancel(&mut state, &mut app));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));
    assert_eq!(app.world.resource::<me_scene::TransactionLog>().undo_len(), initial_undo + 1);

    // Single undo restores initial default.
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, entity, "damage"), None);
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, entity, "damage"), Some(Value::F32(10.0)));
}

#[test]
fn open_dropdown_clears_on_cancel_outside_click_close_menus_and_prepare_play() {
    use crate::inspector_panel::script_input;
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());
    state.selected = Some(entity);
    let _tree = build_tree(&app, &state, entity, 420.0);

    // Toggle open and closed via ScriptOptBtn_.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_some());
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_none());

    // Open and pick option via ScriptOptPick_.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    let _tree = build_tree(&app, &state, entity, 420.0);
    assert!(script_input::press(&mut state, &mut app, "ScriptOptPick_1_mode_1", [0.0; 2], false));
    assert_eq!(saved(&app, entity, "mode"), Some(Value::Str("heavy".into())));
    assert!(state.script_ui.open_dropdown.is_none());

    // cancel() closes open dropdown and returns true.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_some());
    assert!(script_input::cancel(&mut state, &mut app));
    assert!(state.script_ui.open_dropdown.is_none());

    // Clicking outside ScriptOptBtn_/ScriptOptPick_ clears open_dropdown.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_some());
    let _ = script_input::press(&mut state, &mut app, "SceneView", [0.0; 2], false);
    assert!(state.script_ui.open_dropdown.is_none());

    // close_menus() clears open_dropdown.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_some());
    state.close_menus();
    assert!(state.script_ui.open_dropdown.is_none());

    // prepare_play() clears open_dropdown.
    assert!(script_input::press(&mut state, &mut app, "ScriptOptBtn_1_mode", [0.0; 2], false));
    assert!(state.script_ui.open_dropdown.is_some());
    actions::prepare_play(&mut state, &mut app);
    assert!(state.script_ui.open_dropdown.is_none());
}

#[test]
fn multiline_shift_enter_inserts_newline_and_renders_draft_height_and_ime() {
    use crate::inspector_panel::script_input;
    use winit::keyboard::KeyCode;
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());
    state.selected = Some(entity);

    let target = super::FieldTarget { entity, slot: 1, name: "notes".into(), axis: None, element: None };
    actions::begin_draft(&mut state, target, &Value::Str("a\nb".into()));
    state.script_ui.draft.as_mut().unwrap().replace = false;
    assert!(script_input::key(&mut state, &mut app, KeyCode::Enter, false, true, false));
    assert!(script_input::key(&mut state, &mut app, KeyCode::Enter, false, true, false));
    assert!(state.script_ui.draft.is_some());
    assert_eq!(state.script_ui.draft.as_ref().unwrap().text, "a\nb\n\n");

    state.ime_preedit = "中".into();
    let tree = build_tree(&app, &state, entity, 420.0);
    let notes = find_rect(&tree, "ScriptField_1_notes").expect("missing multiline box");
    // 4 lines ("a", "b", "", "中"): 4 * 15 + 12 = 72px (taller than 2-line min 56px).
    assert!((notes.height - 72.0).abs() < 0.01, "expected 72px, got {}", notes.height);
    assert!(label_text(&tree, "ScriptField_1_notes::text::3").is_some_and(|t| t.contains('中')));

    // Plain Enter commits draft.
    assert!(script_input::key(&mut state, &mut app, KeyCode::Enter, false, false, false));
    assert!(state.script_ui.draft.is_none());
    assert_eq!(saved(&app, entity, "notes"), Some(Value::Str("a\nb\n\n".into())));
}

#[test]
fn options_validation_sets_explicit_status_message() {
    let fixture = DrawerFixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = setup(&fixture, &mut app, Vec::new());
    let target = super::FieldTarget { entity, slot: 1, name: "mode".into(), axis: None, element: None };
    let (declared, _) = actions::field(&state, &app, &target).unwrap();
    state.status_message.clear();
    assert!(!actions::accepts_range(&mut state, &declared, &Value::Str("invalid_mode".into())));
    assert!(state.status_message.contains("Must be one of the declared options"), "got: {}", state.status_message);
}
