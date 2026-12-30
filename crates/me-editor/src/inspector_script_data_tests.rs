use super::{Fixture, actions, assets, rect, script};
use super::super::{script_data, script_input, script_ui::FieldTarget};
use crate::{controls::EditorInputController, controls_ctx::hover_name, state::EditorState, workspace::layout_published_workspace};
use me_app::App;
use me_asset::{AssetMeta, ImporterKind};
use me_base::AssetGuid;
use me_ecs::{Entity, LocalTransform, WorldTransform};
use me_scene::{SceneName, TransactionLog};
use me_script::{ScriptComponents, ScriptFieldEntry, ScriptFieldValue as Value, ScriptSlot};
use me_ui::{UiStyle, UiTree, WidgetKind};
use std::fs;
use winit::event::{ElementState, MouseButton};

const FIELD: &str = "ScriptField_Asset_1_stats";
const BOW: &str = "assets/Data/Bow.data.json";
const OTHER: &str = "assets/Data/Ammo.data.json";
const MOVED: &str = "assets/Data/New.data.json";
const SCRIPT: &str = "assets/Use.js";

fn write(project: &Fixture, path: &str, schema: &str) -> AssetGuid {
    let file = project.0.join(path);
    fs::write(&file, format!(r#"{{"version":1,"schema":"{schema}","fields":{{"damage":"i32"}},"values":{{"damage":7}}}}"#)).unwrap();
    AssetMeta::load_or_create(&file, path, ImporterKind::Raw).unwrap().guid
}

fn setup() -> (Fixture, App, EditorState, Entity, AssetGuid) {
    let project = Fixture::new();
    fs::create_dir(project.0.join("assets/Data")).unwrap();
    fs::write(project.0.join(SCRIPT), r#"export default { fields: {
        stats: {type:"asset",dataSchema:"WeaponStats"}, amount:{type:"i32"}
    }};"#).unwrap();
    let script_guid = AssetMeta::load_or_create(&project.0.join(SCRIPT), SCRIPT, ImporterKind::Script).unwrap().guid;
    let guid = write(&project, BOW, "WeaponStats");
    write(&project, OTHER, "AmmoStats");
    let mut app = crate::build_editor_app(true);
    let slot = ScriptSlot { slot_id: 1, script_path: SCRIPT.into(), script_guid: Some(script_guid), ..Default::default() };
    let owner = app.world.spawn((LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneName("Archer".into()), ScriptComponents::from_slots(vec![slot], 2))).id();
    let mut state = EditorState::for_project(project.0.clone(), project.0.join("assets"));
    state.refresh_assets();
    state.open_folder(project.0.join("assets/Data"));
    state.select_entity(Some(owner), &app);
    (project, app, state, owner, guid)
}

fn target(entity: Entity) -> FieldTarget { FieldTarget { entity, slot: 1, name: "stats".into(), axis: None, element: None } }
fn saved(app: &App, owner: Entity) -> Option<Value> { actions::saved(actions::slot(app, owner, 1).unwrap(), "stats").cloned() }
fn binding(guid: AssetGuid, path: &str) -> Value { Value::AssetRef { guid: Some(guid), path: path.into() } }

#[test]
fn typed_data_pointer_drop_checks_schema_and_survives_undo_redo_and_reopen() {
    let (project, mut app, mut state, owner, guid) = setup();
    let mut pointer = EditorInputController::default();
    for path in [OTHER, BOW] {
        let item = state.project_items().iter().position(|item| item.path == project.0.join(path)).unwrap();
        let tree = layout_published_workspace(&mut app, &state, 1600.0, 1080.0);
        for (name, edge) in [(format!("ProjItem_{item}"), ElementState::Pressed), (FIELD.to_owned(), ElementState::Released)] {
            let r = rect(&tree, &name);
            let (x, y) = (r.x + r.width / 2.0, r.y + r.height / 2.0);
            assert_eq!(hover_name(&tree, x, y), name);
            pointer.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
            pointer.handle_mouse_button(MouseButton::Left, edge, &tree, &mut state, &mut app, None);
        }
        assert_eq!(saved(&app, owner), (path == BOW).then(|| binding(guid, BOW)));
    }
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
    assert_eq!(state.undo(&mut app).as_deref(), Some("set_script_field"));
    assert_eq!(saved(&app, owner), None);
    assert_eq!(state.redo(&mut app).as_deref(), Some("set_script_field"));
    let scene = project.0.join("assets/Test.mscene.ron");
    state.active_scene_path = Some(scene.clone());
    assert!(state.try_save_current_scene(&mut app), "{}", state.status_message);
    let mut restored = crate::build_editor_app(true);
    let mut reopened = EditorState::for_project(project.0.clone(), project.0.join("assets"));
    reopened.try_load_mscene_path_into_viewport(&scene, &mut restored, None).unwrap();
    let owner = restored.world.query::<(Entity, &SceneName)>().iter(&restored.world).find(|(_, name)| name.0 == "Archer").unwrap().0;
    assert_eq!(saved(&restored, owner), Some(binding(guid, BOW)));
}

#[test]
fn typed_data_locate_fits_between_picker_and_reset_across_inspector_widths() {
    let (_project, app, state, owner, _) = setup();
    for width in [235.0, 260.0, 319.0, 320.0, 350.0, 400.0] {
        let mut tree = UiTree::new();
        let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(720.0), ..Default::default() });
        tree.set_root(root);
        script::build(&mut tree, &app, &state, root, owner, width);
        tree.compute_layout(width, 720.0);
        let picker = rect(&tree, FIELD);
        let locate = rect(&tree, "ScriptFieldPing_1_stats");
        let reset = rect(&tree, "ScriptFieldReset_1_stats");
        assert!(picker.width >= 20.0 && picker.x + picker.width <= locate.x && locate.x + locate.width <= reset.x && reset.x + reset.width <= width + 0.5, "{width}: {picker:?} {locate:?} {reset:?}");
        if width < 320.0 {
            assert!((locate.width - 22.0).abs() < 0.5, "{width}: {locate:?}");
        } else {
            let label = rect(&tree, "ScriptFieldPing_1_stats::lbl");
            assert!(label.width >= crate::kit::measure("Locate", 12.0, me_ui::FontKind::Sans) && label.x + label.width <= locate.x + locate.width, "{width}: {label:?} {locate:?}");
        }
    }
}

#[test]
fn typed_data_picker_filters_rows_rechecks_guid_and_rejects_missing_registration() {
    let (project, mut app, mut state, owner, guid) = setup();
    let path = project.0.join(BOW);
    let meta = AssetMeta::sidecar_path(&path);
    let id = format!("ScriptPick_Data_{guid}");
    assert!(actions::trigger_field(&mut state, &mut app, owner, FIELD));
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorBody", WidgetKind::Panel, UiStyle { width: Some(235.0), height: Some(720.0), ..Default::default() });
    tree.set_root(root);
    script::build(&mut tree, &app, &state, root, owner, 235.0);
    tree.compute_layout(235.0, 720.0);
    script_input::attach_popup(&mut tree, root, &state, &mut app, [235.0, 720.0]);
    tree.compute_layout(235.0, 720.0);
    assert_eq!(tree.iter().filter(|(_, n)| n.name.starts_with("ScriptPick_Data_") && !n.name.contains("::")).count(), 1);
    for name in [FIELD, &id, "ScriptPick_None"] {
        let r = rect(&tree, name);
        assert!(r.width >= 20.0 && r.height >= 20.0 && r.x >= 0.0 && r.x + r.width <= 235.5, "{name} {r:?}");
    }
    let mut changed = AssetMeta::for_path(BOW, ImporterKind::Raw);
    changed.guid = AssetGuid::from_hash(b"replaced while picker was open");
    changed.write(&path).unwrap();
    assert!(script_input::press(&mut state, &mut app, &id, [0.0; 2], false));
    assert_eq!(saved(&app, owner), None);
    fs::remove_file(&meta).unwrap();
    assets::assign_asset(&mut state, &mut app, &target(owner), Some(&path));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    changed.write(&path).unwrap();
    assert!(actions::trigger_field(&mut state, &mut app, owner, FIELD));
    assert!(script_input::press(&mut state, &mut app, &format!("ScriptPick_Data_{}", changed.guid), [0.0; 2], false));
    assert_eq!(saved(&app, owner), Some(binding(changed.guid, BOW)));
    state.is_playing = true;
    assets::assign_asset(&mut state, &mut app, &target(owner), None);
    assert_eq!(saved(&app, owner), Some(binding(changed.guid, BOW)));
    state.is_playing = false;
    assets::assign_asset(&mut state, &mut app, &target(owner), None);
    assert_eq!(saved(&app, owner), None);
}

#[test]
fn typed_data_paste_is_atomic_and_keeps_the_guid_on_move() {
    let (project, mut app, mut state, owner, guid) = setup();
    let other = AssetMeta::read(&project.0.join(OTHER), OTHER, ImporterKind::Raw).unwrap();
    let mut copied = actions::slot(&app, owner, 1).unwrap().clone();
    copied.fields = vec![
        ScriptFieldEntry { name: "amount".into(), value: Value::I32(22) },
        ScriptFieldEntry { name: "stats".into(), value: binding(other.guid, BOW) },
    ];
    state.script_ui.copied = Some(copied.clone());
    for command in ["PasteValues", "PasteNew"] { actions::slot_action(&mut state, &mut app, owner, 1, command); }
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 0);
    assert_eq!(app.world.get::<ScriptComponents>(owner).unwrap().slots.len(), 1);
    assert!(actions::slot(&app, owner, 1).unwrap().fields.is_empty());
    assert_eq!(script_data::resolve(&state, Some("WeaponStats"), Some(guid), BOW), Some(project.0.join(BOW)));
    fs::rename(project.0.join(BOW), project.0.join(MOVED)).unwrap();
    fs::rename(project.0.join(format!("{BOW}.meta")), project.0.join(format!("{MOVED}.meta"))).unwrap();
    let mut decoy = AssetMeta::for_path(BOW, ImporterKind::Raw);
    decoy.guid = AssetGuid::from_hash(b"decoy");
    fs::copy(project.0.join(MOVED), project.0.join(BOW)).unwrap();
    decoy.write(&project.0.join(BOW)).unwrap();
    state.refresh_assets();
    assert_eq!(script_data::resolve(&state, Some("WeaponStats"), Some(guid), BOW), Some(project.0.join(MOVED)));
    copied.fields[1].value = binding(guid, BOW);
    state.script_ui.copied = Some(copied);
    actions::slot_action(&mut state, &mut app, owner, 1, "PasteValues");
    assert_eq!(saved(&app, owner), Some(binding(guid, MOVED)));
    assert_eq!(actions::saved(actions::slot(&app, owner, 1).unwrap(), "amount"), Some(&Value::I32(22)));
    assert_eq!(app.world.resource::<TransactionLog>().undo_len(), 1);
}
