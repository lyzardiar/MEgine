use super::{Fixture, actions, assets, rect, script};
use super::super::{script_input, script_ui::FieldTarget};
use crate::{controls_ctx::hover_name, state::{EditorState, FocusPanel}};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_scene::{SceneName, TransactionLog};
use me_script::{ScriptComponents, ScriptFieldValue as Value, ScriptSlot};
use me_ui::{UiStyle, UiTree, WidgetKind};

fn setup() -> (Fixture, App, EditorState, Entity) {
    let fixture = Fixture::new();
    let path = "assets/Lists.mjs";
    std::fs::write(fixture.0.join(path), r#"export default { fields: {
        counts: {type: 'i32[]', default: [2, 5]},
        points: {type: 'vec3[]', default: [[1, 2, 3]]},
        colors: {type: 'color[]', default: [[1, 0, 0, 1]]},
        icons: {type: 'asset[]', default: [null, null]},
        targets: {type: 'entity[]', default: [null, null]}
    } };"#).unwrap();
    let mut app = crate::build_editor_app(true);
    let owner = app.world.spawn((LocalTransform::IDENTITY, SceneName("List owner".into()), ScriptComponents::from_slots(
        vec![ScriptSlot { slot_id: 1, script_path: path.into(), ..Default::default() }], 2))).id();
    let mut state = EditorState::for_project(fixture.0.clone(), fixture.0.join("assets"));
    state.selected = Some(owner);
    state.focus_panel = FocusPanel::Inspector;
    (fixture, app, state, owner)
}

fn layout(app: &App, state: &EditorState, owner: Entity, width: f32) -> UiTree {
    let mut tree = UiTree::new();
    let root = tree.spawn("InspectorContent", WidgetKind::Panel, UiStyle { width: Some(width), height: Some(1800.0), ..Default::default() });
    tree.set_root(root);
    script::build(&mut tree, app, state, root, owner, width);
    tree.compute_layout(width, 1800.0);
    tree
}

fn control(tree: &UiTree, owner: Entity, prefix: &str, field: &str, index: usize) -> String {
    tree.iter().find_map(|(_, node)| {
        let target = FieldTarget::parse(owner, &node.name, prefix)?;
        (target.name == field && target.element.is_some_and(|item| item.index == index)).then(|| node.name.clone())
    }).unwrap_or_else(|| panic!("Missing {prefix} for {field}[{index}]"))
}

fn center(tree: &UiTree, id: &str) -> [f32; 2] {
    let bounds = rect(tree, id);
    let point = [bounds.x + bounds.width * 0.5, bounds.y + bounds.height * 0.5];
    assert_eq!(hover_name(tree, point[0], point[1]), id);
    point
}

fn saved(app: &App, owner: Entity, name: &str) -> Option<Value> { actions::saved(actions::slot(app, owner, 1).unwrap(), name).cloned() }
fn history(app: &App) -> usize { app.world.resource::<TransactionLog>().undo_len() }

#[test]
fn list_controls_commit_ordered_edits_and_reject_stale_rows() {
    let (_fixture, mut app, mut state, owner) = setup();
    let initial = history(&app);
    let menu = |app: &App, state: &EditorState| layout(app, state, owner, 420.0);
    let tree = menu(&app, &state);
    let add = control(&tree, owner, "ScriptListAdd_", "counts", 2);
    assert!(script_input::press(&mut state, &mut app, &add, center(&tree, &add), false));
    assert_eq!(saved(&app, owner, "counts"), Some(Value::I32List(vec![2, 5, 0])));
    let tree = menu(&app, &state);
    let field = control(&tree, owner, "ScriptField_", "counts", 2);
    assert!(script_input::press(&mut state, &mut app, &field, center(&tree, &field), false));
    assert!(actions::finish_scrub(&mut state, &mut app));
    actions::input_text(&mut state, "8");
    actions::commit_draft(&mut state, &mut app);
    assert_eq!(saved(&app, owner, "counts"), Some(Value::I32List(vec![2, 5, 8])));

    let tree = menu(&app, &state);
    let up = control(&tree, owner, "ScriptListUp_", "counts", 2);
    let old_remove = control(&tree, owner, "ScriptListRemove_", "counts", 1);
    assert!(script_input::press(&mut state, &mut app, &up, center(&tree, &up), false));
    assert!(script_input::press(&mut state, &mut app, &old_remove, center(&tree, &old_remove), false));
    assert_eq!(saved(&app, owner, "counts"), Some(Value::I32List(vec![2, 8, 5])));
    assert_eq!(history(&app), initial + 3);

    let tree = menu(&app, &state);
    let remove = control(&tree, owner, "ScriptListRemove_", "counts", 1);
    assert!(script_input::press(&mut state, &mut app, &remove, center(&tree, &remove), false));
    assert_eq!(saved(&app, owner, "counts"), None);
    assert_eq!(history(&app), initial + 4);
    assert_eq!(state.undo(&mut app).as_deref(), Some("remove_script_list_item"));
    assert_eq!(saved(&app, owner, "counts"), Some(Value::I32List(vec![2, 8, 5])));
    assert_eq!(state.redo(&mut app).as_deref(), Some("remove_script_list_item"));
    assert_eq!(saved(&app, owner, "counts"), None);
}

#[test]
fn list_layout_keeps_item_inputs_and_actions_visible() {
    let (_fixture, app, state, owner) = setup();
    for width in [200.0, 259.0, 260.0, 339.0, 340.0, 420.0] {
        let tree = layout(&app, &state, owner, width);
        let controls = [
            control(&tree, owner, "ScriptListAdd_", "points", 1),
            control(&tree, owner, "ScriptListRemove_", "points", 0),
            control(&tree, owner, "ScriptField_", "points_X", 0),
            control(&tree, owner, "ScriptField_", "points_Y", 0),
            control(&tree, owner, "ScriptField_", "points_Z", 0),
        ];
        let mut bounds = Vec::new();
        for id in &controls {
            let row = rect(&tree, id);
            let min_width = if id.starts_with("ScriptField_") { if width < 260.0 { width * 0.7 } else { 48.0 } } else { 20.0 };
            assert!(row.width >= min_width && row.x >= 0.0 && row.x + row.width <= width, "{id}: {row:?}");
            center(&tree, id);
            for prior in &bounds {
                let prior: &me_ui::UiRect = prior;
                assert!(row.x + row.width <= prior.x || prior.x + prior.width <= row.x ||
                    row.y + row.height <= prior.y || prior.y + prior.height <= row.y, "{id}: {row:?} overlaps {prior:?}");
            }
            bounds.push(row);
        }
    }
}

#[test]
fn narrow_vector_list_edits_one_axis_and_undo_restores_default() {
    let (_fixture, mut app, mut state, owner) = setup();
    let tree = layout(&app, &state, owner, 200.0);
    let id = control(&tree, owner, "ScriptField_", "points_Y", 0);
    let row = rect(&tree, &id);
    let point = [row.x + 45.0, row.y + row.height * 0.5];
    assert_eq!(hover_name(&tree, point[0], point[1]), id);
    assert!(script_input::press(&mut state, &mut app, &id, point, false));
    assert!(actions::finish_scrub(&mut state, &mut app));
    actions::input_text(&mut state, "7");
    actions::commit_draft(&mut state, &mut app);
    assert_eq!(saved(&app, owner, "points"), Some(Value::Vec3List(vec![[1.0, 7.0, 3.0]])));
    assert!(state.undo(&mut app).is_some());
    assert_eq!(saved(&app, owner, "points"), None);
}

#[test]
fn list_references_accept_asset_and_entity_drops_at_the_hit_index() {
    let (fixture, mut app, mut state, owner) = setup();
    let relative = "assets/Icon.txt";
    let path = fixture.0.join(relative);
    std::fs::write(&path, "Asset").unwrap();
    let guid = me_asset::AssetMeta::load_or_create(&path, relative, me_asset::ImporterKind::Raw).unwrap().guid;
    state.refresh_assets();
    let entity = app.world.spawn((LocalTransform::IDENTITY, SceneName("Reference".into()))).id();
    let tree = layout(&app, &state, owner, 420.0);
    let initial = history(&app);

    let asset = control(&tree, owner, "ScriptField_Asset_", "icons", 1);
    assert!(assets::drop_asset(&tree, &mut state, &mut app, center(&tree, &asset), &path, Some(owner)));
    let list = saved(&app, owner, "icons").unwrap();
    assert_eq!(list.list_get(0), Some(Value::AssetRef { guid: None, path: String::new() }));
    assert_eq!(list.list_get(1), Some(Value::AssetRef { guid: Some(guid), path: relative.into() }));

    let target = control(&tree, owner, "ScriptField_Entity_", "targets", 1);
    assert!(assets::drop_entity(&tree, center(&tree, &target), &mut state, &mut app, &target, entity, Some(owner)));
    let list = saved(&app, owner, "targets").unwrap();
    assert_eq!(list.list_get(0), Some(Value::EntityRef(me_script::ScriptEntityRef::Unassigned)));
    assert!(matches!(list.list_get(1), Some(Value::EntityRef(reference)) if reference.target(&app.world) == Some(entity)));
    assert_eq!(history(&app), initial + 2);
}

#[test]
fn list_color_preview_cancels_or_confirms_as_one_edit() {
    let (_fixture, mut app, mut state, owner) = setup();
    let tree = layout(&app, &state, owner, 420.0);
    let id = control(&tree, owner, "ScriptField_", "colors", 0);
    let initial = history(&app);
    let rgba = [0.0, 0.5, 1.0, 1.0];
    for cancel in [true, false] {
        assert!(actions::trigger_field(&mut state, &mut app, owner, &id));
        actions::apply_color(&mut state, &mut app, rgba);
        assert_eq!(actions::color(&state, &app), rgba);
        assert_eq!(saved(&app, owner, "colors"), None);
        assert_eq!(history(&app), initial);
        assert!(actions::finish_preview(&mut state, &mut app, cancel));
        assert_eq!(saved(&app, owner, "colors"), (!cancel).then(|| Value::ColorList(vec![rgba])));
        assert_eq!(history(&app), initial + usize::from(!cancel));
    }
}

#[test]
fn oversized_saved_list_shows_reset_without_building_item_controls() {
    let (_fixture, mut app, mut state, owner) = setup();
    let limit = me_script::MAX_SCRIPT_LIST_LEN;
    let oversized = Value::I32List(vec![0; limit + 1]);
    let mut components = app.world.get_mut::<ScriptComponents>(owner).unwrap();
    components.slots[0].fields.push(me_script::ScriptFieldEntry { name: "counts".into(), value: oversized.clone() });
    let tree = layout(&app, &state, owner, 200.0);
    assert!(tree.iter().any(|(_, node)| node.name.starts_with("ScriptListOverflow_1_counts")));
    assert!(!tree.iter().any(|(_, node)| ["ScriptListRow_", "ScriptListAdd_"].iter().any(|prefix| {
        FieldTarget::parse(owner, &node.name, prefix).is_some_and(|target| target.name == "counts")
    })));
    let reset = "ScriptListReset_1_counts";
    let initial = history(&app);
    assert!(script_input::press(&mut state, &mut app, reset, center(&tree, reset), false));
    assert_eq!(saved(&app, owner, "counts"), None);
    assert_eq!(history(&app), initial + 1);
    let tree = layout(&app, &state, owner, 200.0);
    assert!(!tree.iter().any(|(_, node)| node.name.starts_with("ScriptListOverflow_1_counts")));
    control(&tree, owner, "ScriptField_", "counts", 0);
}
