//! Targeted UI-tree and transaction regressions with no window or renderer.

use super::{script, script_actions as actions, script_assets as assets};
use crate::{console_panel, controls_ctx, state::{EditorState, FocusPanel}, theme_ext::pk, workspace::find_rect};
use me_app::App;
use me_ecs::Entity;
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue, ScriptSlot};
use me_ui::{UiRect, UiStyle, UiTree, WidgetKind};
use std::{path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tmp/docs-artifacts/script-inspector-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        Self(root.canonicalize().unwrap())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn scene(fixture: &Fixture, app: &mut App) -> (EditorState, Entity) {
    let file = fixture.0.join("assets/Behaviour.mjs");
    std::fs::write(&file, r#"export default {fields: {
        enabled: {type:"bool"}, count: {type:"i32"}, speed: {type:"f32"},
        bounds: {type:"vec2"}, offset: {type:"vec3"}, tint: {type:"color"},
        label: {type:"string"}, target: {type:"entity"}, asset: {type:"asset"}
    }};"#).unwrap();
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    let entity = app.world.spawn((me_scene::SceneName("Script owner".into()), ScriptComponents::from_slots(vec![
        ScriptSlot {
            slot_id: 1,
            script_path: "assets/Behaviour.mjs".into(),
            fields: vec![
                ScriptFieldEntry { name: "speed".into(), value: ScriptFieldValue::F32(1.0) },
                ScriptFieldEntry { name: "label".into(), value: ScriptFieldValue::I32(12) },
                ScriptFieldEntry { name: "formerName".into(), value: ScriptFieldValue::Bool(true) },
            ],
            ..Default::default()
        },
        ScriptSlot { slot_id: 2, script_path: "assets/long_missing_behaviour_name_for_wrapping.mjs".into(), ..Default::default() },
    ], 3))).id();
    state.selected = Some(entity);
    state.focus_panel = FocusPanel::Inspector;
    (state, entity)
}

fn rect(tree: &UiTree, name: &str) -> UiRect { find_rect(tree, name).unwrap_or_else(|| panic!("Missing node {name}")) }

#[test]
fn script_inspector_geometry_and_hit_targets() {
    let fixture = Fixture::new();
    let mut app = App::new();
    let (state, entity) = scene(&fixture, &mut app);
    let mut tree = UiTree::new();
    let parent = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(1200.0), ..Default::default() });
    tree.set_root(parent);
    script::build(&mut tree, &app, &state, parent, entity, 200.0);
    tree.compute_layout(200.0, 1200.0);

    assert!(find_rect(&tree, "ScriptMoveUp_1").is_none());
    assert!(rect(&tree, "Fold_Script_1::lbl").width >= 96.0);
    assert_eq!(rect(&tree, "ScriptProperty_1_speed::override").width, 3.0);
    assert_eq!(rect(&tree, "ScriptProperty_1_speed::override").height, 42.0);
    let xy = ["X", "Y", "Z"].map(|axis| rect(&tree, &format!("ScriptField_1_offset_{axis}")));
    assert!(xy.windows(2).all(|rows| rows[0].x == rows[1].x && rows[0].y + rows[0].height <= rows[1].y));
    assert!(rect(&tree, "ScriptProperty_1_speed::lbl").y < rect(&tree, "ScriptField_1_speed").y);
    for id in ["ScriptEnable_1", "ScriptAssetPick_1", "ScriptLocate_1", "ScriptOpen_1", "ScriptMenu_1", "ScriptField_1_tint", "ScriptFieldReset_1_speed", "ScriptField_Entity_1_target", "ScriptField_Asset_1_asset", "ScriptFieldAdopt_1_label", "ScriptOrphanPrune_1", "ScriptOrphanDel_1_formerName", "ScriptRemove_2", "ScriptRebind_2"] {
        let bounds = rect(&tree, id);
        assert!(bounds.width >= 20.0 && bounds.x >= 0.0 && bounds.x + bounds.width <= 200.0, "{id} {bounds:?}");
        let hit = controls_ctx::hover_name(&tree, bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5);
        assert_eq!(hit, id);
    }
    let style = tree.iter().find(|(_, node)| node.name == "Fold_Script_2").unwrap().1.style;
    assert_eq!(style.fill_color, crate::theme_ext::hex(0x2E1A1E));
    let override_color = tree.iter().find(|(_, node)| node.name == "ScriptProperty_1_speed::override").unwrap().1.style.fill_color;
    assert_eq!(override_color, pk::PINK);
    assert!(find_rect(&tree, "ScriptMissing::identity::1").is_some());
    assert!(!state.scene_dirty);
}

#[test]
fn script_inspector_transactions_and_schema_failure_protection() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    let count = |app: &App| app.world.resource::<me_scene::TransactionLog>().undo_len();
    let value = |app: &App| actions::saved(actions::slot(app, entity, 1).unwrap(), "speed").cloned();
    let initial = Some(ScriptFieldValue::F32(1.0));
    let base = count(&app);
    assert!(actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 50.0));
    actions::move_scrub(&mut state, &mut app, 66.0);
    actions::move_scrub(&mut state, &mut app, 95.0);
    assert_ne!(value(&app), initial);
    assert_eq!(count(&app), base);
    assert!(!state.scene_dirty);
    assert!(actions::finish_preview(&mut state, &mut app, true));
    assert_eq!(value(&app), initial);

    assert!(actions::begin_scrub(&mut state, &app, "ScriptField_1_speed", 50.0));
    actions::move_scrub(&mut state, &mut app, 95.0);
    actions::finish_scrub(&mut state, &mut app);
    let edited = value(&app);
    assert_eq!(count(&app), base + 1);
    let target = super::script_ui::FieldTarget { entity, slot: 1, name: "speed".into(), axis: None };
    actions::begin_draft(&mut state, target, edited.as_ref().unwrap());
    actions::input_text(&mut state, "NaN");
    actions::commit_draft(&mut state, &mut app);
    assert_eq!(value(&app), edited);
    assert_eq!(count(&app), base + 1);
    assert!(state.script_ui.flashing("ScriptField_1_speed"));
    assert!(state.scene_dirty);
    state.undo(&mut app).unwrap();
    assert_eq!(value(&app), initial);
    state.redo(&mut app).unwrap();
    assert_eq!(value(&app), edited);

    std::fs::write(fixture.0.join("assets/Behaviour.mjs"), "export default {").unwrap();
    let original = actions::slot(&app, entity, 1).cloned().unwrap();
    actions::prune(&mut state, &mut app, entity, 1, None);
    assert_eq!(actions::slot(&app, entity, 1), Some(&original));
    assert_eq!(count(&app), base + 1);
}

#[test]
fn script_inspector_routes_picker_and_drag_drops() {
    let fixture = Fixture::new();
    let mut app = crate::build_editor_app(true);
    let (mut state, entity) = scene(&fixture, &mut app);
    let other = app.world.spawn(me_scene::SceneName("Reference".into())).id();
    let path = fixture.0.join("assets/Behaviour.mjs");
    state.refresh_assets();
    let mut popup = UiTree::new();
    let root = popup.spawn("Root", WidgetKind::Panel, UiStyle { width: Some(880.0), height: Some(640.0), ..Default::default() });
    popup.set_root(root);
    assert!(super::script_input::press(&mut state, &mut app, "ScriptAddMenu", [640.0, 450.0], false));
    super::script_input::attach_popup(&mut popup, root, &state, &mut app, [880.0, 640.0]);
    popup.compute_layout(880.0, 640.0);
    assert!(find_rect(&popup, "ScriptMenuSearchInput").is_some());
    assert!(find_rect(&popup, "AddScript_Empty").is_some());
    assert!(find_rect(&popup, "AddScript_CreateAndAttach").is_some());
    let item = popup.iter().find(|(_, node)| node.name.starts_with("AddScript_Asset_") && !node.name.contains("::")).unwrap().1.name.clone();
    assert!(super::script_input::press(&mut state, &mut app, &item, [0.0, 0.0], false));
    assert!(actions::slot(&app, entity, 3).unwrap().script_guid.is_some());

    let drop = |state: &mut EditorState, app: &mut App, id: String| {
        let mut tree = UiTree::new();
        let hit = tree.spawn(id, WidgetKind::Panel, UiStyle { width: Some(200.0), height: Some(30.0), ..Default::default() });
        tree.set_root(hit);
        tree.compute_layout(200.0, 30.0);
        assets::drop_asset(&tree, state, app, [100.0, 15.0], &path)
    };
    assert!(drop(&mut state, &mut app, format!("HierRow_{}", other.to_bits())));
    assert!(actions::slot(&app, other, 1).is_some());
    state.inspector_locked = true;
    state.locked_entity = Some(entity);
    state.selected = Some(other);
    assert!(drop(&mut state, &mut app, "InspectorBody".into()));
    assert!(actions::slot(&app, entity, 4).is_some());
    assert!(drop(&mut state, &mut app, "ScriptAssetPick_2".into()));
    assert_eq!(actions::slot(&app, entity, 2).unwrap().script_path, "assets/Behaviour.mjs");
    assert!(drop(&mut state, &mut app, "ScriptField_Asset_1_asset".into()));
    assert!(matches!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "asset"), Some(ScriptFieldValue::AssetRef { guid: Some(_), .. })));
    assert!(assets::drop_entity(&mut state, &mut app, "ScriptField_Entity_1_target", other));
    assert!(matches!(actions::saved(actions::slot(&app, entity, 1).unwrap(), "target"), Some(ScriptFieldValue::EntityRef(reference)) if reference.target(&app.world) == Some(other)));
}

#[test]
fn script_inspector_creates_paired_asset_and_compact_console() {
    let fixture = Fixture::new();
    let mut app = App::new();
    let (mut state, entity) = scene(&fixture, &mut app);
    let path = assets::create(&mut state, false).unwrap();
    let meta = assets::safe_meta(&state, &path).unwrap();
    assert_eq!(meta.importer, me_asset::ImporterKind::Script);
    assert_eq!(state.focused_input, crate::state::FocusedInput::ProjectRename);
    assert!(!state.scene_dirty);

    state.clear_console();
    state.push_console("ERR", "[Script assets/Behaviour.mjs#1] Boom".into(), Some(me_script::ScriptLogOrigin {
        entity_bits: Some(entity.to_bits()), slot_id: Some(1), entity_name: Some("Script owner".into()), script_path: "assets/Behaviour.mjs".into(), ..Default::default()
    }), false);
    state.console_search = "script owner".into();
    for (height, detail) in [(140.0, None), (160.0, Some(62.0)), (200.0, Some(96.0))] {
        let mut tree = UiTree::new();
        let root = console_panel::build_console_body(&mut tree, &app, &state, 419.0, height);
        tree.set_root(root);
        tree.compute_layout(419.0, height);
        assert_eq!(find_rect(&tree, "ConsoleDetailPane").map(|rect| rect.height), detail);
        let filter = rect(&tree, "ConsoleFilter_Err");
        assert!(filter.x + filter.width <= 419.0);
        assert!(find_rect(&tree, "ConsoleRow_0").is_some());
    }
}
